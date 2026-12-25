//! `OpenCode` runtime trait, shared request/result types and the high-level prompt orchestration.
//!
//! P2-02 worker shell / P2-06 executor can depend on [`OpenCodeRuntime`] and
//! [`run_agent_prompt`] without reaching into HTTP/SSE internals. [`super::OpenCodeClient`] is the
//! real implementation and [`super::FakeRuntime`] is the deterministic in-memory runtime for CI.

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::exec::CancelToken;

use super::error::{OpenCodeError, OpenCodeResult};
use super::events::{OpenCodeEvent, OpenCodeEventKind};

/// Boxed future used by the object-safe runtime trait.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Callback receiving bounded, redacted events while a session runs.
pub type EventCallback<'a> = &'a mut (dyn FnMut(&OpenCodeEvent) + Send);

/// Scope for starting/attaching to the runtime.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuntimeScope {
    /// Prepared worktree directory used as the `OpenCode` working directory.
    pub working_directory: Option<PathBuf>,
    /// Run-scoped temp/root directory for isolated `OpenCode` config/data/cache subdirectories.
    pub run_root: Option<PathBuf>,
}

/// Result of a successful health/version probe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeHealth {
    /// Reported `OpenCode` version.
    pub version: String,
    /// Accepted version prefixes/exact versions configured for this adapter.
    pub accepted_versions: Vec<String>,
    /// Health endpoint path that answered.
    pub health_path: String,
}

/// Session creation request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateSessionRequest {
    /// Working directory the session runs in (the prepared worktree).
    pub working_directory: PathBuf,
    /// Human-readable session title.
    pub title: String,
    /// Optional `OpenCode` agent name.
    pub agent: Option<String>,
    /// Optional `OpenCode` model reference (`provider/id#variant`).
    pub model: Option<String>,
}

/// Session identity returned by `POST /api/session`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    /// `OpenCode` session id.
    pub id: String,
    /// Directory reported by `OpenCode`, when present.
    pub directory: Option<String>,
    /// Session title reported by `OpenCode`, when present.
    pub title: Option<String>,
}

/// Options for waiting for stream completion.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamOptions {
    /// Optional overall wait deadline overriding the adapter default.
    pub timeout: Option<Duration>,
    /// Optional idle timeout overriding the adapter default.
    pub idle_timeout: Option<Duration>,
}

/// Terminal signal observed by the stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompletionSignal {
    /// Session became idle normally; check the transcript outcome for success/failure.
    Idle,
    /// Session emitted an explicit agent/session error.
    Error {
        /// Redacted, bounded error code/type.
        code: Option<String>,
        /// Redacted, bounded message.
        message: String,
    },
}

/// Bounded result of consuming the event stream until completion/error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamOutcome {
    /// Terminal completion signal.
    pub completion: CompletionSignal,
    /// Total valid SSE events observed for the expected session.
    pub events_seen: u64,
    /// Mapped events emitted to the callback (bounded by `max_events`).
    pub events_emitted: u64,
    /// Events skipped due to malformed JSON/oversized payload/non-attributable session.
    pub skipped_events: u64,
    /// True when mapped event count/text hit a configured cap.
    pub events_truncated: bool,
    /// Usage aggregated from every mapped usage event on the stream, including events that
    /// were not forwarded to the callback because the event cap was reached.
    #[serde(default)]
    pub usage: UsageInfo,
    /// Stream wait duration in milliseconds.
    pub duration_ms: u64,
}

/// Token/cost usage values; absent fields stay `None` rather than being invented.
///
/// Numeric fields hold the known consumption subtotal (sum of every reported step/counter) while
/// the `*_complete` flags record whether every observed step actually reported that counter.
/// A known subtotal with `*_complete = false` is partial consumption, not a fabricated total.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageInfo {
    /// Input/prompt tokens (known subtotal).
    pub input_tokens: Option<u64>,
    /// Output/completion tokens (known subtotal).
    pub output_tokens: Option<u64>,
    /// Reasoning tokens when reported.
    pub reasoning_tokens: Option<u64>,
    /// Cache-read tokens when reported.
    pub cache_read_tokens: Option<u64>,
    /// Cache-write tokens when reported.
    pub cache_write_tokens: Option<u64>,
    /// Cost in integer micro-units (known subtotal).
    pub cost_micros: Option<u64>,
    /// True when every observed step/source reported input tokens.
    #[serde(default)]
    pub input_complete: bool,
    /// True when every observed step/source reported output tokens.
    #[serde(default)]
    pub output_complete: bool,
    /// True when every observed step/source reported cost.
    #[serde(default)]
    pub cost_complete: bool,
}

impl UsageInfo {
    /// Total tokens (`input + output`) when both counters are complete.
    #[must_use]
    pub fn total_tokens(&self) -> Option<u64> {
        if !self.tokens_complete() {
            return None;
        }
        match (self.input_tokens, self.output_tokens) {
            (Some(input), Some(output)) => Some(input.saturating_add(output)),
            _ => None,
        }
    }

    /// True when both token counters were reported completely.
    #[must_use]
    pub const fn tokens_complete(&self) -> bool {
        self.input_complete && self.output_complete
    }

    /// Returns `(input_tokens, output_tokens, cost_micros)` with missing values as zero for the
    /// shared worker `TokenUsage` contract.
    #[must_use]
    pub const fn to_contract_usage(&self) -> (u64, u64, u64) {
        (
            match self.input_tokens {
                Some(value) => value,
                None => 0,
            },
            match self.output_tokens {
                Some(value) => value,
                None => 0,
            },
            match self.cost_micros {
                Some(value) => value,
                None => 0,
            },
        )
    }
}

/// Usage counters observed for one streamed message/step (or anonymous session snapshot).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct StreamUsageStep {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cost_micros: Option<u64>,
}

impl StreamUsageStep {
    fn observe(&mut self, event: &OpenCodeEvent) {
        // Per-step and session-level events are cumulative snapshots. A replayed or out-of-order
        // older snapshot must never lower consumption already observed; keep the largest known
        // subtotal per counter and leave missing counters untouched.
        merge_known(&mut self.input_tokens, event.input_tokens);
        merge_known(&mut self.output_tokens, event.output_tokens);
        merge_known(&mut self.cost_micros, event.cost_micros);
    }

    const fn is_empty(&self) -> bool {
        self.input_tokens.is_none() && self.output_tokens.is_none() && self.cost_micros.is_none()
    }
}

fn merge_known(slot: &mut Option<u64>, value: Option<u64>) {
    if let Some(value) = value {
        *slot = Some(slot.map_or(value, |previous| previous.max(value)));
    }
}

/// Usage counters observed on the event stream.
///
/// Events carrying a `message_id` (for example one `message.updated` /
/// `step-finish` per billed model step) are tracked per message: repeated cumulative updates for
/// the same message keep the largest known counter per field (never double-counted and never
/// lowered by an out-of-order replay), while distinct billed steps are summed into the session
/// total. Completed-step events (`step-finish` / `session.step.ended`) without a message id are
/// still per-step observations: a `step-finish` part is keyed by its part id so replayed updates
/// merge while distinct parts (even with identical counters) sum, and other completed steps are
/// tracked individually rather than being merged into the cumulative session snapshot. Multiple
/// distinct part ids sharing one message id remain distinct billed steps, while message-level
/// updates for that message act as the cumulative message aggregate: per counter the larger of
/// the message aggregate and the sum of its distinct parts is used so updates and parts never
/// double count the same billed call. Events without a message id that are session-level
/// cumulative snapshots (for example `session.usage.updated`) behave as one cumulative snapshot
/// bucket, also keeping the largest known counter per field. Within a step or bucket, a partial
/// event never erases a previously known counter. Known consumption subtotals stay independent
/// from completeness flags. The accumulator is only a fallback for missing/failed final stats; it
/// is never added to stats values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamUsage {
    /// Known reported input subtotal across all observed steps.
    pub input_tokens: Option<u64>,
    /// Known reported output subtotal across all observed steps.
    pub output_tokens: Option<u64>,
    /// Known reported cost subtotal in integer micro-units across all observed steps.
    pub cost_micros: Option<u64>,
    /// True when every observed step reported input tokens.
    pub input_complete: bool,
    /// True when every observed step reported output tokens.
    pub output_complete: bool,
    /// True when every observed step reported cost.
    pub cost_complete: bool,
    /// Canonical step cells keyed by `part:<part_id>`, `message:<message_id>` or, for completed
    /// steps without either identity, `event:<root_event_id>`.
    steps: BTreeMap<String, StreamUsageStep>,
    /// Part id -> message id when a linked part+message event identifies the owning message.
    /// Part identity stays authoritative across replays that include or omit a message id.
    part_messages: BTreeMap<String, String>,
    /// Message-level observations grouped by message id and then by their root event id (or a
    /// shared base layer when the event had no id). Message-level events for one message are
    /// cumulative snapshots: their cell keeps the maximum known counter across layers. Keeping
    /// layers separate lets an event id that later gains a part identity move its own step
    /// contribution into that part instead of masking distinct parts sharing the message.
    message_layers: BTreeMap<String, BTreeMap<String, StreamUsageStep>>,
    /// Root JSON event id -> canonical step cell. Replaying the same semantic event with or
    /// without a message/part identity must land in one cell in either delivery order.
    event_cells: BTreeMap<String, String>,
    /// Completed-step events that lacked a message id, a part id and a root event id. Each is a
    /// distinct billed step observation (even when every counter is missing), never a cumulative
    /// snapshot.
    unidentified_steps: Vec<StreamUsageStep>,
    anonymous: StreamUsageStep,
    /// Authoritative aggregate of the complete stream when the runtime supplies one. When present,
    /// its known values and completeness flags win per counter; an incomplete (`None`) counter
    /// retains any known callback subtotal with completeness false so consumption is never lost
    /// and a partial callback value is never fabricated as a complete total.
    complete: Option<UsageInfo>,
}

impl StreamUsage {
    /// True for completed-step usage events (which may lack a message id and still represent an
    /// individual billed step) as opposed to session-level cumulative snapshots.
    fn is_completed_step_event(event: &OpenCodeEvent) -> bool {
        matches!(
            event.event_type.as_str(),
            "session.step.ended" | "message.part.updated"
        )
    }

    /// Resolves the canonical step cell for a part event, unifying replays that carry a message
    /// id with replays that omit it while keeping distinct part ids as distinct billed steps.
    fn step_key_for_part(&mut self, part_id: &str, message_id: Option<&str>) -> String {
        if let Some(message_id) = message_id {
            self.part_messages
                .entry(part_id.to_owned())
                .or_insert_with(|| message_id.to_owned());
        }
        format!("part:{part_id}")
    }

    fn step_key_for_message(message_id: &str) -> String {
        format!("message:{message_id}")
    }

    fn message_layer_key(event_id: Option<&str>) -> String {
        match event_id {
            Some(event_id) => format!("event:{event_id}"),
            None => "base".to_owned(),
        }
    }

    /// Merges known counters from one step observation into another. Values are cumulative
    /// observations of the same billed unit, so the largest known counter wins per field.
    fn merge_step(target: &mut StreamUsageStep, source: &StreamUsageStep) {
        merge_known(&mut target.input_tokens, source.input_tokens);
        merge_known(&mut target.output_tokens, source.output_tokens);
        merge_known(&mut target.cost_micros, source.cost_micros);
    }

    /// Rebuilds a message cell as the per-counter maximum of its event layers. Message-level
    /// observations for one message are cumulative snapshots; keeping the layers separate lets a
    /// later part identity move that event's own contribution without hiding other parts.
    fn sync_message_cell(&mut self, message_id: &str) {
        let key = Self::step_key_for_message(message_id);
        let Some(layers) = self.message_layers.get(message_id) else {
            self.steps.remove(&key);
            return;
        };
        if layers.is_empty() {
            self.message_layers.remove(message_id);
            self.steps.remove(&key);
            return;
        }
        let mut combined = StreamUsageStep::default();
        for layer in layers.values() {
            Self::merge_step(&mut combined, layer);
        }
        self.steps.insert(key, combined);
    }

    /// Removes one root event's contribution from a message aggregate and returns it so a replay
    /// that now identifies a part can move the contribution into that part cell.
    fn take_message_layer(&mut self, message_id: &str, event_id: &str) -> Option<StreamUsageStep> {
        let layer_key = Self::message_layer_key(Some(event_id));
        let removed = self
            .message_layers
            .get_mut(message_id)
            .and_then(|layers| layers.remove(&layer_key));
        if removed.is_some() {
            self.sync_message_cell(message_id);
        }
        removed
    }

    /// Moves an existing step cell into another canonical cell, keeping the largest known
    /// counter per field so a replay that gains or drops a message/part identity is never
    /// double-counted or allowed to lower known consumption. Every event id aliased to the old
    /// cell is redirected so later replays resolve consistently.
    fn merge_cells(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        let Some(from_step) = self.steps.remove(from) else {
            return;
        };
        Self::merge_step(self.steps.entry(to.to_owned()).or_default(), &from_step);
        for cell in self.event_cells.values_mut() {
            if cell == from {
                to.clone_into(cell);
            }
        }
    }

    /// Records one streamed event when it carries usage counters.
    #[allow(clippy::too_many_lines)]
    pub fn observe(&mut self, event: &OpenCodeEvent) {
        if event.kind != OpenCodeEventKind::Usage {
            return;
        }
        let event_id = event.event_id.as_deref();
        if let Some(part_id) = event.part_id.as_deref() {
            let key = self.step_key_for_part(part_id, event.message_id.as_deref());
            if let Some(existing) = event_id.and_then(|id| self.event_cells.get(id).cloned()) {
                if let Some(previous_message) = existing.strip_prefix("message:") {
                    // A replay that previously carried only a message id now carries a part id:
                    // preserve the message link and move only this event's own contribution into
                    // the part so other parts sharing the message remain distinct additive steps
                    // while the message's remaining cumulative layers still compete by maximum.
                    if let Some(event_id) = event_id
                        && let Some(layer) = self.take_message_layer(previous_message, event_id)
                    {
                        Self::merge_step(self.steps.entry(key.clone()).or_default(), &layer);
                    }
                    self.part_messages
                        .entry(part_id.to_owned())
                        .or_insert_with(|| previous_message.to_owned());
                } else {
                    self.merge_cells(&existing, &key);
                }
            }
            if let Some(id) = event_id {
                self.event_cells.insert(id.to_owned(), key.clone());
            }
            self.steps.entry(key).or_default().observe(event);
        } else if let Some(message_id) = event.message_id.as_deref() {
            let mutable_key = Self::step_key_for_message(message_id);
            let mut part_cell = None;
            if let Some(existing) = event_id.and_then(|id| self.event_cells.get(id).cloned()) {
                if let Some(part_id) = existing.strip_prefix("part:") {
                    // A replay that previously carried a part id now carries only a message id:
                    // keep the authoritative part cell and link it into the message group.
                    self.part_messages
                        .entry(part_id.to_owned())
                        .or_insert_with(|| message_id.to_owned());
                    part_cell = Some(existing);
                } else if let Some(previous_message) = existing.strip_prefix("message:") {
                    if previous_message != message_id {
                        let old_key = Self::step_key_for_message(previous_message);
                        if let Some(layers) = self.message_layers.remove(previous_message) {
                            let target_layers = self
                                .message_layers
                                .entry(message_id.to_owned())
                                .or_default();
                            for (layer_key, step) in layers {
                                Self::merge_step(
                                    target_layers.entry(layer_key).or_default(),
                                    &step,
                                );
                            }
                        } else if let Some(old_step) = self.steps.remove(&old_key) {
                            let target_layer = self
                                .message_layers
                                .entry(message_id.to_owned())
                                .or_default()
                                .entry(Self::message_layer_key(None))
                                .or_default();
                            Self::merge_step(target_layer, &old_step);
                        }
                        self.sync_message_cell(previous_message);
                        for cell in self.event_cells.values_mut() {
                            if cell == &old_key {
                                mutable_key.clone_into(cell);
                            }
                        }
                    }
                } else {
                    // A replay that previously carried no identity now carries a message id:
                    // move the single-event cell's counters into this event's message layer.
                    if let Some(old_step) = self.steps.remove(&existing) {
                        let layer = self
                            .message_layers
                            .entry(message_id.to_owned())
                            .or_default()
                            .entry(Self::message_layer_key(event_id))
                            .or_default();
                        Self::merge_step(layer, &old_step);
                    }
                }
            }
            if let Some(existing) = part_cell {
                if let Some(id) = event_id {
                    self.event_cells.insert(id.to_owned(), existing.clone());
                }
                self.steps.entry(existing).or_default().observe(event);
            } else {
                let layer = self
                    .message_layers
                    .entry(message_id.to_owned())
                    .or_default()
                    .entry(Self::message_layer_key(event_id))
                    .or_default();
                layer.observe(event);
                self.sync_message_cell(message_id);
                if let Some(id) = event_id {
                    self.event_cells.insert(id.to_owned(), mutable_key);
                }
            }
        } else if Self::is_completed_step_event(event)
            || event_id.is_some_and(|id| {
                self.event_cells.contains_key(id)
                    || matches!(
                        event.event_type.as_str(),
                        "message.updated" | "message.usage" | "usage"
                    )
            })
        {
            if let Some(event_id) = event_id {
                if let Some(existing) = self.event_cells.get(event_id).cloned() {
                    if let Some(message_id) = existing.strip_prefix("message:") {
                        if !self.message_layers.contains_key(message_id)
                            && let Some(old_step) = self.steps.remove(&existing)
                        {
                            let base = self
                                .message_layers
                                .entry(message_id.to_owned())
                                .or_default()
                                .entry(Self::message_layer_key(None))
                                .or_default();
                            Self::merge_step(base, &old_step);
                        }
                        let layer = self
                            .message_layers
                            .entry(message_id.to_owned())
                            .or_default()
                            .entry(Self::message_layer_key(Some(event_id)))
                            .or_default();
                        layer.observe(event);
                        self.sync_message_cell(message_id);
                    } else {
                        self.steps.entry(existing).or_default().observe(event);
                    }
                } else {
                    let key = format!("event:{event_id}");
                    self.event_cells.insert(event_id.to_owned(), key.clone());
                    self.steps.entry(key).or_default().observe(event);
                }
            } else {
                let mut step = StreamUsageStep::default();
                step.observe(event);
                self.unidentified_steps.push(step);
            }
        } else {
            self.anonymous.observe(event);
        }
        self.recompute();
    }

    /// Records the authoritative aggregate observed by the runtime across the complete stream.
    ///
    /// This covers usage events that arrived after the callback event cap and therefore were not
    /// forwarded to `on_event`. The aggregate never adds to callback-observed totals: a known
    /// aggregate counter wins with its completeness flag, while an aggregate counter that could
    /// not be determined (for example one distinct billed step omitted cost) keeps any known
    /// callback subtotal with completeness false instead of discarding observed consumption or
    /// fabricating a complete total.
    pub fn observe_usage_info(&mut self, usage: &UsageInfo) {
        self.complete = Some(usage.clone());
        self.recompute();
    }

    /// True when any usage event or authoritative aggregate was observed, even if every combined
    /// counter stayed unknown (`None`).
    #[must_use]
    pub(crate) fn has_observed_usage(&self) -> bool {
        self.complete.is_some()
            || !self.steps.is_empty()
            || !self.unidentified_steps.is_empty()
            || !self.anonymous.is_empty()
    }

    #[allow(clippy::too_many_lines)]
    fn recompute(&mut self) {
        // Build billing groups. A part cell without a message id is its own step. Part cells
        // sharing a message id are distinct steps whose sum competes with that message's
        // cumulative message-level updates; the larger known value wins per counter so replayed
        // message updates never double count the parts and distinct parts still sum.
        let mut message_cells: BTreeMap<String, StreamUsageStep> = BTreeMap::new();
        let mut message_parts: BTreeMap<String, Vec<StreamUsageStep>> = BTreeMap::new();
        let mut ungrouped_parts: Vec<StreamUsageStep> = Vec::new();
        for (key, step) in &self.steps {
            if let Some(message_id) = key.strip_prefix("message:") {
                message_cells.insert(message_id.to_owned(), step.clone());
            } else if let Some(part_id) = key.strip_prefix("part:") {
                if let Some(message_id) = self.part_messages.get(part_id) {
                    message_parts
                        .entry(message_id.clone())
                        .or_default()
                        .push(step.clone());
                } else {
                    ungrouped_parts.push(step.clone());
                }
            } else if key.starts_with("event:") {
                // A completed step identified only by its root event id stays its own step cell.
                ungrouped_parts.push(step.clone());
            }
        }
        let mut message_ids: Vec<String> = message_cells
            .keys()
            .chain(message_parts.keys())
            .cloned()
            .collect();
        message_ids.sort_unstable();
        message_ids.dedup();
        let mut groups: Vec<(Option<StreamUsageStep>, Vec<StreamUsageStep>)> = Vec::new();
        for message_id in message_ids {
            let message = message_cells.remove(&message_id);
            let parts = message_parts.remove(&message_id).unwrap_or_default();
            groups.push((message, parts));
        }
        for step in ungrouped_parts {
            groups.push((None, vec![step]));
        }
        for step in &self.unidentified_steps {
            groups.push((None, vec![step.clone()]));
        }

        // Every observed per-step event participates in completeness coverage, including an event
        // that carried no counters at all: that is an explicit missing observation and must mark
        // each counter incomplete rather than being filtered away.
        let aggregate = |selector: fn(&StreamUsageStep) -> Option<u64>| -> (Option<u64>, bool) {
            let mut total: Option<u64> = None;
            let mut missing = false;
            for (message, parts) in &groups {
                let (value, complete) = if parts.is_empty() {
                    let value = message.as_ref().and_then(selector);
                    (value, value.is_some())
                } else {
                    let mut parts_total: Option<u64> = None;
                    let mut parts_missing = false;
                    for part in parts {
                        match selector(part) {
                            Some(value) => {
                                parts_total = Some(parts_total.unwrap_or(0).saturating_add(value));
                            }
                            None => parts_missing = true,
                        }
                    }
                    let parts_complete = !parts_missing;
                    let message_value = message.as_ref().and_then(selector);
                    let value = match (parts_total, message_value) {
                        (Some(parts), Some(message)) => Some(parts.max(message)),
                        (Some(parts), None) => Some(parts),
                        (None, Some(message)) => Some(message),
                        (None, None) => None,
                    };
                    (value, parts_complete)
                };
                if let Some(value) = value {
                    total = Some(total.unwrap_or(0).saturating_add(value));
                }
                if !complete {
                    missing = true;
                }
            }
            let complete = !groups.is_empty() && !missing;
            (total, complete)
        };
        let (step_input, step_input_complete) = aggregate(|step| step.input_tokens);
        let (step_output, step_output_complete) = aggregate(|step| step.output_tokens);
        let (step_cost, step_cost_complete) = aggregate(|step| step.cost_micros);

        // Per-message/step events are the finer-grained accounting source. Anonymous events are
        // session-level cumulative snapshots (for example `session.usage.updated`), so adding one
        // on top of the per-step total would double count the same billed model calls. For each
        // counter independently, keep the larger known subtotal (cumulative snapshot vs step sum)
        // and keep completeness separate: a stale snapshot can never turn an incomplete per-step
        // counter into a complete total, while a missing counter keeps its known partial subtotal
        // instead of discarding consumption already observed.
        // A session-level snapshot can only be complete when there are no per-step observations
        // that omitted that counter. If any observed step (including a distinct unreported
        // completed step, or an explicit-zero snapshot) lacks the counter, keep the known
        // snapshot subtotal but leave completeness false.
        let has_steps = !groups.is_empty();
        let merge = |step: Option<u64>, step_complete: bool, snap: Option<u64>| match (step, snap) {
            (Some(step), Some(snap)) if snap >= step => (Some(snap), step_complete),
            (Some(step), Some(_stale)) => (Some(step), step_complete),
            (Some(step), None) => (Some(step), step_complete),
            (None, Some(snap)) => (Some(snap), !has_steps),
            (None, None) => (None, false),
        };
        let (input_tokens, input_complete) =
            merge(step_input, step_input_complete, self.anonymous.input_tokens);
        let (output_tokens, output_complete) = merge(
            step_output,
            step_output_complete,
            self.anonymous.output_tokens,
        );
        let (cost_micros, cost_complete) =
            merge(step_cost, step_cost_complete, self.anonymous.cost_micros);

        // The runtime aggregate is authoritative for values it could determine. When it could not
        // determine a counter (`None`) but callback events observed a known partial subtotal,
        // retain that known subtotal with completeness false instead of dropping consumption or
        // fabricating a complete total. Values and completeness flags stay independent per counter.
        let merge_authoritative =
            |callback: Option<u64>, aggregate: Option<u64>, aggregate_complete: bool| {
                match aggregate {
                    Some(value) => (Some(value), aggregate_complete),
                    None => (callback, false),
                }
            };
        if let Some(complete) = &self.complete {
            (self.input_tokens, self.input_complete) =
                merge_authoritative(input_tokens, complete.input_tokens, complete.input_complete);
            (self.output_tokens, self.output_complete) = merge_authoritative(
                output_tokens,
                complete.output_tokens,
                complete.output_complete,
            );
            (self.cost_micros, self.cost_complete) =
                merge_authoritative(cost_micros, complete.cost_micros, complete.cost_complete);
        } else {
            self.input_tokens = input_tokens;
            self.input_complete = input_complete;
            self.output_tokens = output_tokens;
            self.output_complete = output_complete;
            self.cost_micros = cost_micros;
            self.cost_complete = cost_complete;
        }
    }

    /// True when no streamed event reported any usage counter.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.input_tokens.is_none() && self.output_tokens.is_none() && self.cost_micros.is_none()
    }

    /// Converts the observed counters into [`UsageInfo`], keeping missing values `None`.
    #[must_use]
    pub const fn usage_info(&self) -> UsageInfo {
        UsageInfo {
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
            reasoning_tokens: None,
            cache_read_tokens: None,
            cache_write_tokens: None,
            cost_micros: self.cost_micros,
            input_complete: self.input_complete,
            output_complete: self.output_complete,
            cost_complete: self.cost_complete,
        }
    }

    /// Fills only `None` usage fields on final stats; authoritative stats (including explicit
    /// zero) always win and streamed values are never added on top of reported stats.
    pub fn fill_missing(&self, stats: &mut SessionStats) {
        if stats.usage.input_tokens.is_none() {
            stats.usage.input_tokens = self.input_tokens;
            stats.usage.input_complete = self.input_tokens.is_some() && self.input_complete;
        }
        if stats.usage.output_tokens.is_none() {
            stats.usage.output_tokens = self.output_tokens;
            stats.usage.output_complete = self.output_tokens.is_some() && self.output_complete;
        }
        if stats.usage.cost_micros.is_none() {
            stats.usage.cost_micros = self.cost_micros;
            stats.usage.cost_complete = self.cost_micros.is_some() && self.cost_complete;
        }
    }

    /// Builds fallback stats when final stats are unavailable after a completed stream.
    #[must_use]
    pub fn fallback_stats(
        &self,
        session_id: &str,
        outcome: Option<SessionOutcome>,
        duration_ms: Option<u64>,
    ) -> SessionStats {
        SessionStats {
            session_id: session_id.to_owned(),
            model: None,
            usage: self.usage_info(),
            outcome,
            duration_ms,
        }
    }
}

/// Session outcome reported by `OpenCode`'s idle message/session info.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionOutcome {
    /// The session finished normally.
    Succeeded,
    /// The session failed with an agent/provider error.
    Failed,
    /// The session was interrupted (for example by abort/cancellation).
    Interrupted,
}

impl SessionOutcome {
    /// Stable lowercase wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
        }
    }
}

impl fmt::Display for SessionOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Session statistics parsed from `OpenCode` with missing fields preserved as `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStats {
    /// Session id these stats belong to.
    pub session_id: String,
    /// Model id/reference when reported.
    pub model: Option<String>,
    /// Token/cost usage.
    pub usage: UsageInfo,
    /// Outcome when reported by the session info.
    pub outcome: Option<SessionOutcome>,
    /// Session duration in milliseconds when derivable from created/updated timestamps.
    pub duration_ms: Option<u64>,
}

/// Structured error attached to an `OpenCode` idle/failed message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionError {
    /// Redacted, bounded error code/type.
    pub code: Option<String>,
    /// Redacted, bounded message.
    pub message: String,
}

/// Bounded transcript summary derived from `OpenCode` session messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptSummary {
    /// Final assistant text in the current turn, redacted and bounded.
    pub summary: String,
    /// Outcome from the latest idle message, when present.
    pub outcome: Option<SessionOutcome>,
    /// Error from the latest idle message, when present.
    pub error: Option<SessionError>,
    /// Number of message entries examined (bounded by the adapter limit).
    pub message_count: usize,
}

impl TranscriptSummary {
    /// Validate the success path after checking explicit transcript failures. An idle
    /// event or a successful statistics request alone cannot authenticate a verdict.
    pub(crate) fn confirmed_outcome(&self, stats: &SessionStats) -> OpenCodeResult<SessionOutcome> {
        match stats.outcome {
            Some(SessionOutcome::Failed) => {
                return Err(OpenCodeError::agent_failed(
                    None,
                    "OpenCode final session stats reported failure",
                ));
            }
            Some(SessionOutcome::Interrupted) => {
                return Err(OpenCodeError::interrupted(
                    "OpenCode final session stats reported an interruption",
                ));
            }
            Some(SessionOutcome::Succeeded) | None => {}
        }
        if self.outcome != Some(SessionOutcome::Succeeded) || self.error.is_some() {
            return Err(OpenCodeError::protocol(
                "transcript",
                "OpenCode did not confirm successful completion of the latest turn",
            ));
        }
        Ok(SessionOutcome::Succeeded)
    }
}

/// High-level prompt request used by the worker executor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptRunRequest {
    /// Prepared worktree directory.
    pub working_directory: PathBuf,
    /// Session title (for example `run:{run_id}`).
    pub title: String,
    /// Server-rendered, redacted prompt text.
    pub prompt: String,
    /// Optional `OpenCode` agent name overriding the config default.
    pub agent: Option<String>,
    /// Optional `OpenCode` model reference overriding the config default.
    pub model: Option<String>,
    /// Optional prompt wall-clock timeout overriding the config default.
    pub timeout: Option<Duration>,
    /// Optional SSE idle timeout overriding the config default.
    pub idle_timeout: Option<Duration>,
}

/// Successful result of running one prompt to completion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptRunResult {
    /// `OpenCode` session id.
    pub session_id: String,
    /// Bounded, redacted latest assistant summary.
    pub summary: String,
    /// Session outcome.
    pub outcome: SessionOutcome,
    /// Session token/cost stats.
    pub stats: SessionStats,
    /// Total mapped events emitted to the callback.
    pub events_emitted: u64,
    /// Events skipped due to malformed/oversized/non-matching content.
    pub skipped_events: u64,
    /// True when event emission hit the configured cap.
    pub events_truncated: bool,
    /// Total orchestration duration in milliseconds.
    pub duration_ms: u64,
}

/// Object-safe `OpenCode` runtime interface used by the worker shell and run executor.
///
/// Implementations: [`super::OpenCodeClient`] (HTTP+SSE adapter) and [`super::FakeRuntime`]
/// (deterministic in-memory runtime for tests/e2e).
pub trait OpenCodeRuntime: Send + Sync {
    /// Optional health and active sessions for this instance only.
    fn probe_active(&self) -> BoxFuture<'_, Option<atrium_contracts::worker::WorkerOpenCodeLive>> {
        Box::pin(async { None })
    }

    /// Optional V2 Go subscription meters. Never return credentials or workspace metadata.
    fn go_meters<'a>(
        &'a self,
        _directory: &'a std::path::Path,
    ) -> BoxFuture<'a, Option<Vec<atrium_contracts::quota::Reading>>> {
        Box::pin(async { None })
    }

    /// Ensures the runtime is healthy and version-compatible, launching a managed process when
    /// configured.
    fn start(&self, scope: RuntimeScope) -> BoxFuture<'_, OpenCodeResult<RuntimeHealth>>;

    /// Preflights a requested model reference before any session prompt is sent.
    ///
    /// The default implementation accepts the reference; the HTTP adapter validates the model
    /// syntax here and rejects unavailable models when selecting the model during session setup.
    /// Implementations must not fall back to another provider/model when a requested model is
    /// unavailable.
    fn check_model_available<'a>(&'a self, _model: &'a str) -> BoxFuture<'a, OpenCodeResult<()>> {
        Box::pin(async { Ok(()) })
    }

    /// Resolve a role's name against this worktree's V2 primary agents before
    /// creating the session. Runtimes without a separate catalog use the supplied name.
    fn resolve_role_agent<'a>(
        &'a self,
        request: &'a CreateSessionRequest,
        _role: &'a str,
        _read_only: bool,
        _cancel: &'a CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<Option<String>>> {
        Box::pin(async { Ok(request.agent.clone()) })
    }

    /// Best-effort authenticated RPC snapshot. Never derived from the event stream.
    fn modulator_rpc<'a>(&'a self, _session_id: &'a str) -> BoxFuture<'a, Option<String>> {
        Box::pin(async { None })
    }

    /// Creates an `OpenCode` session and selects the requested agent/model when configured.
    fn create_session(
        &self,
        request: CreateSessionRequest,
        cancel: CancelToken,
    ) -> BoxFuture<'_, OpenCodeResult<SessionInfo>>;

    /// Sends a prompt to a session (fire/queue; completion is observed via [`Self::stream`]).
    fn prompt<'a>(
        &'a self,
        session_id: &'a str,
        prompt: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<()>>;

    /// Consumes events until the session becomes idle, errors or the deadline/cancellation fires.
    fn stream<'a>(
        &'a self,
        session_id: &'a str,
        options: StreamOptions,
        cancel: CancelToken,
        on_event: EventCallback<'a>,
    ) -> BoxFuture<'a, OpenCodeResult<StreamOutcome>>;

    /// Aborts/interrupts the session. Implementations tolerate an already-idle/missing session.
    fn abort<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, OpenCodeResult<()>>;

    /// Reads the final transcript summary/outcome for a session.
    fn transcript<'a>(
        &'a self,
        session_id: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<TranscriptSummary>>;

    /// Reads token/cost/outcome stats for a session.
    fn stats<'a>(
        &'a self,
        session_id: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<SessionStats>>;

    /// Stops a managed runtime process (no-op for externally managed/fake runtimes).
    fn stop(&self) -> BoxFuture<'_, OpenCodeResult<()>>;

    /// Stop and attest that the runtime has finished using the checkout. The default
    /// preserves it: a successful no-op stop of an external service is insufficient.
    fn stop_and_confirm(&self) -> BoxFuture<'_, bool> {
        Box::pin(async move {
            let _ = self.stop().await;
            false
        })
    }

    /// Takes usage observed during the most recent stream for `session_id`, including usage
    /// events that arrived after the callback event cap or after a timeout/cancellation ended
    /// the stream in an error. Callers merge it once as a cumulative snapshot so actual model
    /// consumption is preserved when final stats are missing or fail.
    fn take_stream_usage(&self, session_id: &str) -> Option<UsageInfo> {
        let _ = session_id;
        None
    }
}

/// Runs one prompt through the runtime trait: health/start, create session, send prompt, stream
/// events, inspect the transcript outcome, fetch stats and return a bounded result.
///
/// On timeout, cancellation or a stream transport failure it attempts a best-effort `abort` before
/// returning the typed error. An `OpenCode` agent error (`session.error` or failed idle outcome)
/// returns [`OpenCodeError::AgentFailed`] (task-attributable); transport/version/protocol/timeout
/// errors are infrastructure-shaped via the shared core classifier.
///
/// Builds the fail-closed error returned when `OpenCode` omits the actual runtime model identity.
pub(crate) fn model_identity_missing_error(requested: Option<&str>) -> OpenCodeError {
    let message = match requested.map(str::trim).filter(|model| !model.is_empty()) {
        Some(model) => format!(
            "OpenCode completed the session for model '{model}' but omitted the runtime model identity from session stats. The run failed closed before accepting the result; no fallback provider/model was accepted and actual model evidence cannot be fabricated."
        ),
        None => "OpenCode completed the session but omitted the runtime model identity from session stats. The run failed closed before accepting the result; no fallback provider/model was accepted and actual model evidence cannot be fabricated.".to_owned(),
    };
    OpenCodeError::model_identity_missing(message)
}

/// Builds the fail-closed error returned when `OpenCode` reports a runtime model identity that
/// fails credential-safe validation (malformed, missing provider or secret-bearing).
pub(crate) fn model_identity_invalid_error(
    requested: Option<&str>,
    validation_message: &str,
) -> OpenCodeError {
    let message = match requested.map(str::trim).filter(|model| !model.is_empty()) {
        Some(model) => format!(
            "OpenCode completed the session for model '{model}' but reported a runtime model identity that failed validation ({validation_message}). The run failed closed before accepting the result; no fallback provider/model was accepted and invalid actual model evidence was not persisted."
        ),
        None => format!(
            "OpenCode completed the session using its own default model but reported a runtime model identity that failed validation ({validation_message}). The run failed closed before accepting the result; no fallback provider/model was accepted and invalid actual model evidence was not persisted."
        ),
    };
    OpenCodeError::model_identity_invalid(message)
}

/// Validates the runtime-reported actual model identity even when no model was explicitly
/// selected (`OpenCode`'s default model). Credential-safe validation is shared with configured
/// model references so invalid or secret-bearing reported identities fail closed.
///
/// # Errors
///
/// Returns [`OpenCodeError::ModelIdentityMissing`] when the runtime omitted the identity or
/// [`OpenCodeError::ModelIdentityInvalid`] when the reported identity fails validation.
fn validate_runtime_model_identity(
    requested: Option<&str>,
    reported: Option<&str>,
) -> OpenCodeResult<()> {
    let Some(reported) = reported.map(str::trim).filter(|model| !model.is_empty()) else {
        return Err(model_identity_missing_error(requested));
    };
    if let Err(error) = super::config::validate_model_ref(reported) {
        return Err(model_identity_invalid_error(requested, error.message()));
    }
    Ok(())
}

/// Validates the runtime-reported model identity attached to collected session stats and strips
/// any rejected value so successful and failed session paths can never serialize or persist
/// malformed or credential-bearing identities.
///
/// Successful sessions fail closed on the returned error; failed sessions already have their own
/// typed failure and only use this to drop invalid reported-model evidence.
///
/// # Errors
///
/// Returns [`OpenCodeError::ModelIdentityMissing`] when the runtime omitted the identity or
/// [`OpenCodeError::ModelIdentityInvalid`] when the reported identity fails credential-safe
/// validation. In both cases `stats.model` is cleared.
pub(crate) fn validate_and_sanitize_session_stats(
    requested: Option<&str>,
    stats: &mut SessionStats,
) -> OpenCodeResult<()> {
    match validate_runtime_model_identity(requested, stats.model.as_deref()) {
        Ok(()) => Ok(()),
        Err(error) => {
            stats.model = None;
            Err(error)
        }
    }
}

/// Builds an explicit fail-closed error when `OpenCode` reports a different provider or model
/// identity than the selected model. Messages contain only already-redacted model references.
pub(crate) fn model_identity_mismatch_error(
    requested: &str,
    actual: &str,
    mismatch: &super::config::ModelIdentityMismatch,
) -> OpenCodeError {
    if mismatch.provider_changed {
        OpenCodeError::model_substitution(
            requested.to_owned(),
            actual.to_owned(),
            format!(
                "Selected model '{requested}' uses provider '{}' but OpenCode reported runtime model '{actual}' from provider '{}'. Unexpected provider substitution was rejected explicitly; the runtime-reported model is retained as evidence and no fallback provider/model was accepted.",
                mismatch.selected_provider, mismatch.reported_provider
            ),
        )
    } else {
        OpenCodeError::model_identity_substitution(
            requested.to_owned(),
            actual.to_owned(),
            format!(
                "Selected model '{requested}' uses provider '{}' and model '{}' but OpenCode reported runtime model '{actual}' with model '{}'. Unexpected model identity substitution was rejected explicitly; the runtime-reported model is retained as evidence and no fallback provider/model was accepted.",
                mismatch.selected_provider, mismatch.selected_model, mismatch.reported_model
            ),
        )
    }
}

/// Runs one prompt through the runtime trait and returns a typed error classified by the shared
/// core failure rules.
///
/// # Errors
///
/// Returns a typed [`OpenCodeError`] for transport, protocol, session, cancellation/timeout,
/// unavailability or model-identity mismatches.
#[allow(clippy::too_many_lines)]
pub async fn run_agent_prompt(
    runtime: &dyn OpenCodeRuntime,
    request: &PromptRunRequest,
    cancel: CancelToken,
    on_event: EventCallback<'_>,
) -> OpenCodeResult<PromptRunResult> {
    let started = Instant::now();
    let health = runtime
        .start(RuntimeScope {
            working_directory: Some(request.working_directory.clone()),
            run_root: None,
        })
        .await?;
    let _ = health;
    let session = runtime
        .create_session(
            CreateSessionRequest {
                working_directory: request.working_directory.clone(),
                title: request.title.clone(),
                agent: request.agent.clone(),
                model: request.model.clone(),
            },
            cancel.clone(),
        )
        .await?;
    if let Err(error) = runtime
        .prompt(&session.id, &request.prompt, cancel.clone())
        .await
    {
        let _ = runtime.abort(&session.id).await;
        return Err(error);
    }
    let stream_options = StreamOptions {
        timeout: request.timeout,
        idle_timeout: request.idle_timeout,
    };
    let mut streamed_usage = StreamUsage::default();
    let stream_outcome = {
        let mut observe = |event: &OpenCodeEvent| {
            streamed_usage.observe(event);
            on_event(event);
        };
        runtime
            .stream(&session.id, stream_options, cancel.clone(), &mut observe)
            .await
    };
    let stream_outcome = match stream_outcome {
        Ok(outcome) => {
            streamed_usage.observe_usage_info(&outcome.usage);
            outcome
        }
        Err(error) => {
            if error.is_cancelled() || matches!(error, OpenCodeError::Timeout { .. }) {
                let _ = runtime.abort(&session.id).await;
            }
            return Err(error);
        }
    };
    if let CompletionSignal::Error { code, message } = stream_outcome.completion {
        if code.as_deref() == Some("session_deleted") {
            return Err(OpenCodeError::interrupted(message));
        }
        return Err(OpenCodeError::agent_failed(code, message));
    }
    let transcript = runtime.transcript(&session.id, cancel.clone()).await?;
    match transcript.outcome {
        Some(SessionOutcome::Failed) => {
            let (code, message) = transcript.error.map_or_else(
                || (None, "OpenCode session failed".to_owned()),
                |error| (error.code, error.message),
            );
            return Err(OpenCodeError::agent_failed(code, message));
        }
        Some(SessionOutcome::Interrupted) => {
            let message = transcript.error.map_or_else(
                || "OpenCode session was interrupted".to_owned(),
                |error| error.message,
            );
            return Err(OpenCodeError::interrupted(message));
        }
        Some(SessionOutcome::Succeeded) | None => {}
    }
    let stats = match runtime.stats(&session.id, cancel).await {
        Ok(mut stats) => {
            streamed_usage.fill_missing(&mut stats);
            validate_and_sanitize_session_stats(request.model.as_deref(), &mut stats)?;
            let actual = stats.model.as_deref().map_or("", str::trim);
            if let Some(requested) = request.model.as_deref()
                && let Some(mismatch) = super::model_identity_mismatch(requested, actual)
            {
                return Err(model_identity_mismatch_error(requested, actual, &mismatch));
            }
            stats
        }
        Err(_) => {
            // A stats fetch failure after a completed stream must not lose usage already observed
            // on the stream (or turn a finished model run into a retry/double call). Runtime model
            // identity is unavailable when the stats endpoint itself failed, so only usage
            // observed on the stream is retained as fallback evidence.
            streamed_usage.fallback_stats(
                &session.id,
                transcript.outcome,
                Some(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)),
            )
        }
    };
    let outcome = transcript.confirmed_outcome(&stats)?;
    Ok(PromptRunResult {
        session_id: session.id,
        summary: transcript.summary,
        outcome,
        stats,
        events_emitted: stream_outcome.events_emitted,
        skipped_events: stream_outcome.skipped_events,
        events_truncated: stream_outcome.events_truncated,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage_event(
        message_id: Option<&str>,
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        cost_micros: Option<u64>,
    ) -> OpenCodeEvent {
        OpenCodeEvent {
            kind: OpenCodeEventKind::Usage,
            event_type: "message.updated".to_owned(),
            session_id: Some("ses_1".to_owned()),
            text: None,
            tool_name: None,
            tool_status: None,
            event_id: None,
            message_id: message_id.map(str::to_owned),
            part_id: None,
            input_tokens,
            output_tokens,
            cost_micros,
            error_code: None,
            truncated: false,
        }
    }

    #[test]
    fn stream_usage_sums_distinct_steps_and_dedupes_repeated_message_updates() {
        let mut usage = StreamUsage::default();
        usage.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        // Repeated cumulative update for the same step replaces/keeps the larger snapshot rather
        // than adding.
        usage.observe(&usage_event(Some("step-1"), Some(120), Some(25), Some(70)));
        usage.observe(&usage_event(Some("step-2"), Some(40), Some(10), Some(30)));
        // A partial update never erases a previously known counter on the same step.
        usage.observe(&usage_event(Some("step-2"), None, Some(15), None));
        assert_eq!(usage.input_tokens, Some(160));
        assert_eq!(usage.output_tokens, Some(40));
        assert_eq!(usage.cost_micros, Some(100));
    }

    #[test]
    fn stream_usage_does_not_add_session_snapshot_on_top_of_per_step_usage() {
        let mut usage = StreamUsage::default();
        usage.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        usage.observe(&usage_event(Some("step-2"), Some(40), Some(10), Some(30)));
        // Session-level cumulative snapshot includes both steps; adding it would double count.
        usage.observe(&usage_event(None, Some(140), Some(30), Some(90)));
        assert_eq!(usage.input_tokens, Some(140));
        assert_eq!(usage.output_tokens, Some(30));
        assert_eq!(usage.cost_micros, Some(90));

        let mut anonymous_only = StreamUsage::default();
        anonymous_only.observe(&usage_event(None, Some(10), Some(2), Some(0)));
        anonymous_only.observe(&usage_event(None, Some(10), Some(2), Some(0)));
        assert_eq!(anonymous_only.cost_micros, Some(0));
        assert_eq!(anonymous_only.input_tokens, Some(10));
    }

    #[test]
    fn stream_usage_keeps_known_cost_subtotal_but_marks_incomplete_when_a_step_omits_cost() {
        let mut usage = StreamUsage::default();
        usage.observe(&usage_event(Some("step-1"), Some(10), Some(2), Some(5)));
        usage.observe(&usage_event(Some("step-2"), Some(10), Some(2), None));
        assert_eq!(usage.input_tokens, Some(20));
        assert_eq!(usage.output_tokens, Some(4));
        assert_eq!(
            usage.cost_micros,
            Some(5),
            "known cost subtotal must be retained while incompleteness is recorded separately"
        );
        assert!(usage.input_complete);
        assert!(usage.output_complete);
        assert!(!usage.cost_complete);
    }

    #[test]
    fn stream_usage_mixed_steps_keep_known_subtotals_with_incomplete_flags() {
        let mut usage = StreamUsage::default();
        usage.observe(&usage_event(Some("step-1"), Some(100), Some(20), None));
        usage.observe(&usage_event(Some("step-2"), Some(40), None, Some(30)));
        assert_eq!(usage.input_tokens, Some(140));
        assert_eq!(usage.output_tokens, Some(20));
        assert_eq!(usage.cost_micros, Some(30));
        assert!(usage.input_complete);
        assert!(!usage.output_complete);
        assert!(!usage.cost_complete);
        let info = usage.usage_info();
        assert_eq!(info.to_contract_usage(), (140, 20, 30));
        assert!(!info.tokens_complete());
        assert!(!info.cost_complete);
    }

    #[test]
    fn stream_usage_uses_complete_cumulative_snapshot_over_incomplete_step_coverage() {
        let mut usage = StreamUsage::default();
        // Only step-1 was observed as a per-step event; step-2's event is missing.
        usage.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        // The cumulative session snapshot covers both steps in full.
        usage.observe(&usage_event(None, Some(140), Some(30), Some(90)));
        assert_eq!(usage.input_tokens, Some(140));
        assert_eq!(usage.output_tokens, Some(30));
        assert_eq!(usage.cost_micros, Some(90));

        // A cumulative snapshot observed first and then a stale per-step event is still applied.
        let mut snapshot_first = StreamUsage::default();
        snapshot_first.observe(&usage_event(None, Some(140), Some(30), Some(90)));
        snapshot_first.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        assert_eq!(snapshot_first.input_tokens, Some(140));
        assert_eq!(snapshot_first.cost_micros, Some(90));
    }

    #[test]
    fn stream_usage_stale_snapshot_does_not_mark_incomplete_step_counter_complete() {
        let mut usage = StreamUsage::default();
        usage.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        // Stale cumulative snapshot captured after step-1 but before step-2 arrived.
        usage.observe(&usage_event(None, Some(100), Some(20), Some(60)));
        // Step-2 reports tokens but omits its cost; the stale snapshot equals the known cost
        // subtotal and must not make that partial subtotal look complete.
        usage.observe(&usage_event(Some("step-2"), Some(40), Some(10), None));
        assert_eq!(usage.input_tokens, Some(140));
        assert_eq!(usage.output_tokens, Some(30));
        assert_eq!(usage.cost_micros, Some(60));
        assert!(usage.input_complete);
        assert!(usage.output_complete);
        assert!(!usage.cost_complete);
        let info = usage.usage_info();
        assert_eq!(info.to_contract_usage(), (140, 30, 60));
        assert!(!info.cost_complete);

        // Same stale-snapshot rule for a missing token counter.
        let mut tokens = StreamUsage::default();
        tokens.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        tokens.observe(&usage_event(None, Some(100), Some(20), Some(60)));
        tokens.observe(&usage_event(Some("step-2"), None, Some(10), Some(30)));
        assert_eq!(tokens.input_tokens, Some(100));
        assert_eq!(tokens.output_tokens, Some(30));
        assert_eq!(tokens.cost_micros, Some(90));
        assert!(!tokens.input_complete);
        assert!(tokens.output_complete);
        assert!(tokens.cost_complete);
    }

    #[test]
    fn stream_usage_falls_back_to_steps_when_cumulative_snapshot_is_stale() {
        let mut usage = StreamUsage::default();
        usage.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        usage.observe(&usage_event(None, Some(100), Some(20), Some(60)));
        usage.observe(&usage_event(Some("step-2"), Some(40), Some(10), Some(30)));
        assert_eq!(usage.input_tokens, Some(140));
        assert_eq!(usage.output_tokens, Some(30));
        assert_eq!(usage.cost_micros, Some(90));
    }

    #[test]
    fn stream_usage_merges_complementary_token_and_cost_sources_per_counter() {
        // Step events carry tokens only; the cumulative snapshot carries cost only.
        let mut tokens_then_cost = StreamUsage::default();
        tokens_then_cost.observe(&usage_event(Some("step-1"), Some(100), Some(20), None));
        tokens_then_cost.observe(&usage_event(None, None, None, Some(90)));
        assert_eq!(tokens_then_cost.input_tokens, Some(100));
        assert_eq!(tokens_then_cost.output_tokens, Some(20));
        assert_eq!(
            tokens_then_cost.cost_micros,
            Some(90),
            "snapshot cost must be kept even when snapshot tokens are absent"
        );

        // The reverse: step cost only and snapshot tokens only.
        let mut cost_then_tokens = StreamUsage::default();
        cost_then_tokens.observe(&usage_event(Some("step-1"), None, None, Some(60)));
        cost_then_tokens.observe(&usage_event(None, Some(140), Some(30), None));
        assert_eq!(cost_then_tokens.input_tokens, Some(140));
        assert_eq!(cost_then_tokens.output_tokens, Some(30));
        assert_eq!(cost_then_tokens.cost_micros, Some(60));
    }

    #[test]
    fn stream_usage_merges_complete_runtime_aggregate_over_truncated_callback_events() {
        let mut usage = StreamUsage::default();
        // Callback only observed the first step before max_events truncated later events.
        usage.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        // The runtime's complete aggregate includes the truncated step.
        usage.observe_usage_info(&UsageInfo {
            input_tokens: Some(140),
            output_tokens: Some(30),
            reasoning_tokens: None,
            cache_read_tokens: None,
            cache_write_tokens: None,
            cost_micros: Some(90),
            input_complete: true,
            output_complete: true,
            cost_complete: true,
        });
        assert_eq!(usage.input_tokens, Some(140));
        assert_eq!(usage.output_tokens, Some(30));
        assert_eq!(usage.cost_micros, Some(90));
    }

    #[test]
    fn stream_usage_incomplete_aggregate_preserves_known_subtotals_from_callback() {
        // Callback observed step-1 before the event cap truncated step-2, whose cost is missing.
        let mut usage = StreamUsage::default();
        usage.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        // Aggregate across both steps knows tokens but combined cost is incomplete (unknown).
        usage.observe_usage_info(&UsageInfo {
            input_tokens: Some(140),
            output_tokens: Some(30),
            reasoning_tokens: None,
            cache_read_tokens: None,
            cache_write_tokens: None,
            cost_micros: None,
            input_complete: true,
            output_complete: true,
            cost_complete: false,
        });
        assert_eq!(usage.input_tokens, Some(140));
        assert_eq!(usage.output_tokens, Some(30));
        assert_eq!(
            usage.cost_micros,
            Some(60),
            "known callback cost subtotal must be retained when the capped aggregate is incomplete"
        );
        assert!(!usage.cost_complete);

        // The same applies to a token counter that is incomplete across distinct steps: the known
        // callback subtotal is kept while completeness stays false.
        let mut tokens = StreamUsage::default();
        tokens.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        tokens.observe_usage_info(&UsageInfo {
            input_tokens: None,
            output_tokens: Some(30),
            reasoning_tokens: None,
            cache_read_tokens: None,
            cache_write_tokens: None,
            cost_micros: Some(90),
            input_complete: false,
            output_complete: true,
            cost_complete: true,
        });
        assert_eq!(
            tokens.input_tokens,
            Some(100),
            "known callback input subtotal must survive an incomplete aggregate"
        );
        assert!(!tokens.input_complete);
        assert_eq!(tokens.output_tokens, Some(30));
        assert!(tokens.output_complete);
        assert_eq!(tokens.cost_micros, Some(90));
        assert!(tokens.cost_complete);
        assert!(tokens.has_observed_usage());
    }

    #[test]
    fn stream_usage_all_none_step_marks_observed_counters_incomplete() {
        let mut usage = StreamUsage::default();
        usage.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        // A distinct billed step observed with no counters is a missing observation, not a step
        // that can be filtered out of completeness coverage.
        usage.observe(&usage_event(Some("step-2"), None, None, None));
        assert_eq!(usage.input_tokens, Some(100));
        assert_eq!(usage.output_tokens, Some(20));
        assert_eq!(usage.cost_micros, Some(60));
        assert!(!usage.input_complete);
        assert!(!usage.output_complete);
        assert!(!usage.cost_complete);
    }

    #[test]
    fn stream_usage_unidentified_completed_steps_are_steps_not_snapshots() {
        let mut unidentified_event = usage_event(None, Some(40), None, Some(30));
        unidentified_event.event_type = "session.step.ended".to_owned();
        let mut first_unidentified = usage_event(None, Some(100), Some(20), None);
        first_unidentified.event_type = "message.part.updated".to_owned();

        let mut usage = StreamUsage::default();
        usage.observe(&first_unidentified);
        usage.observe(&unidentified_event);
        // Two unidentified completed steps are distinct billed steps and sum per counter; their
        // complementary partial counters retain known subtotals while both counters stay
        // incomplete because each step omitted one side.
        assert_eq!(usage.input_tokens, Some(140));
        assert_eq!(usage.output_tokens, Some(20));
        assert_eq!(usage.cost_micros, Some(30));
        assert!(usage.input_complete);
        assert!(!usage.output_complete);
        assert!(!usage.cost_complete);
        assert!(usage.has_observed_usage());

        // An unreported unidentified completed step must be retained as a missing observation
        // and keep all known consumption subtotals incomplete instead of disappearing.
        let mut unreported = usage_event(None, None, None, None);
        unreported.event_type = "session.step.ended".to_owned();
        let mut missing = StreamUsage::default();
        missing.observe(&usage_event(Some("step-1"), Some(140), Some(20), Some(30)));
        missing.observe(&unreported);
        assert_eq!(missing.input_tokens, Some(140));
        assert_eq!(missing.output_tokens, Some(20));
        assert_eq!(missing.cost_micros, Some(30));
        assert!(!missing.input_complete);
        assert!(!missing.output_complete);
        assert!(!missing.cost_complete);
        assert!(missing.has_observed_usage());
    }

    #[test]
    fn stream_usage_dedupes_replayed_root_event_id_and_sums_distinct_identical_events() {
        let root_event =
            |event_id: &str, input: Option<u64>, output: Option<u64>, cost: Option<u64>| {
                let mut event = usage_event(None, input, output, cost);
                event.event_type = "session.step.ended".to_owned();
                event.event_id = Some(event_id.to_owned());
                event
            };

        let mut usage = StreamUsage::default();
        usage.observe(&root_event("evt_root_1", Some(70), Some(10), Some(15)));
        // Replay of the same root event id without message/part identity must contribute once.
        usage.observe(&root_event("evt_root_1", Some(70), Some(10), Some(15)));
        // A distinct root event id with identical counters is a separate billed step and sums.
        usage.observe(&root_event("evt_root_2", Some(70), Some(10), Some(15)));
        usage.observe(&root_event("evt_root_2", Some(70), Some(10), Some(15)));
        assert_eq!(
            (usage.input_tokens, usage.output_tokens, usage.cost_micros),
            (Some(140), Some(20), Some(30))
        );
        assert!(usage.input_complete);
        assert!(usage.output_complete);
        assert!(usage.cost_complete);

        // A distinct unreported root event keeps known subtotals incomplete without changing them.
        usage.observe(&root_event("evt_root_3", None, None, None));
        assert_eq!(
            (usage.input_tokens, usage.output_tokens, usage.cost_micros),
            (Some(140), Some(20), Some(30))
        );
        assert!(!usage.input_complete);
        assert!(!usage.output_complete);
        assert!(!usage.cost_complete);
    }

    #[test]
    fn stream_usage_dedupes_replayed_unidentified_part_id_and_sums_distinct_identical_parts() {
        let part_event =
            |part_id: &str, input: Option<u64>, output: Option<u64>, cost: Option<u64>| {
                let mut event = usage_event(None, input, output, cost);
                event.event_type = "message.part.updated".to_owned();
                event.part_id = Some(part_id.to_owned());
                event
            };

        let mut usage = StreamUsage::default();
        usage.observe(&part_event("prt_part_1", Some(70), Some(10), Some(15)));
        // Replay of the same `step-finish` part id without a message id must contribute once.
        usage.observe(&part_event("prt_part_1", Some(70), Some(10), Some(15)));
        // A distinct part id with identical counters is a separate billed step and must sum.
        usage.observe(&part_event("prt_part_2", Some(70), Some(10), Some(15)));
        usage.observe(&part_event("prt_part_2", Some(70), Some(10), Some(15)));
        assert_eq!(usage.input_tokens, Some(140));
        assert_eq!(usage.output_tokens, Some(20));
        assert_eq!(usage.cost_micros, Some(30));
        assert!(usage.input_complete);
        assert!(usage.output_complete);
        assert!(usage.cost_complete);
        assert!(usage.has_observed_usage());

        // A subsequent unreported distinct part keeps every known subtotal incomplete without
        // changing the deduplicated consumption subtotals.
        usage.observe(&part_event("prt_part_3", None, None, None));
        assert_eq!(usage.input_tokens, Some(140));
        assert_eq!(usage.output_tokens, Some(20));
        assert_eq!(usage.cost_micros, Some(30));
        assert!(!usage.input_complete);
        assert!(!usage.output_complete);
        assert!(!usage.cost_complete);
    }

    #[test]
    fn stream_usage_dedupes_same_part_id_with_and_without_message_id_in_both_orders() {
        let part_event =
            |part_id: &str, message_id: Option<&str>, input: u64, output: u64, cost: u64| {
                let mut event = usage_event(message_id, Some(input), Some(output), Some(cost));
                event.event_type = "message.part.updated".to_owned();
                event.part_id = Some(part_id.to_owned());
                event
            };

        // Same part replayed first with a message id and then without one; a distinct part id
        // with identical counters is a separate billed step. The unreported distinct part keeps
        // every known subtotal flagged incomplete without altering the known amounts.
        for message_first in [true, false] {
            let mut usage = StreamUsage::default();
            let with_message = part_event("prt_shared", Some("msg_1"), 70, 10, 15);
            let without_message = part_event("prt_shared", None, 70, 10, 15);
            if message_first {
                usage.observe(&with_message);
                usage.observe(&without_message);
            } else {
                usage.observe(&without_message);
                usage.observe(&with_message);
            }
            usage.observe(&part_event("prt_distinct", Some("msg_2"), 70, 10, 15));
            // An entirely unreported distinct part keeps every known subtotal incomplete.
            let mut unreported = usage_event(None, None, None, None);
            unreported.event_type = "message.part.updated".to_owned();
            unreported.part_id = Some("prt_unreported".to_owned());
            usage.observe(&unreported);
            assert_eq!(
                (usage.input_tokens, usage.output_tokens, usage.cost_micros),
                (Some(140), Some(20), Some(30)),
                "message_first={message_first}: replaying one part with/without a message id adds once and distinct parts sum"
            );
            assert!(!usage.input_complete);
            assert!(!usage.output_complete);
            assert!(!usage.cost_complete);
        }
    }

    #[test]
    fn stream_usage_merges_message_only_part_only_and_linked_part_message_in_both_orders() {
        let message_only = usage_event(Some("msg_shared"), Some(140), Some(20), Some(30));
        let mut part_only = usage_event(None, Some(140), Some(20), Some(30));
        part_only.event_type = "message.part.updated".to_owned();
        part_only.part_id = Some("prt_shared".to_owned());
        let mut linked = usage_event(Some("msg_shared"), Some(140), Some(20), Some(30));
        linked.event_type = "message.part.updated".to_owned();
        linked.part_id = Some("prt_shared".to_owned());

        for message_first in [true, false] {
            let mut usage = StreamUsage::default();
            if message_first {
                usage.observe(&message_only);
                usage.observe(&part_only);
            } else {
                usage.observe(&part_only);
                usage.observe(&message_only);
            }
            usage.observe(&linked);
            // A replay of the linked observation must stay idempotent even after the message
            // cell was merged into the part cell.
            usage.observe(&linked);
            assert_eq!(
                (usage.input_tokens, usage.output_tokens, usage.cost_micros),
                (Some(140), Some(20), Some(30)),
                "message_first={message_first}: one billed step reported via message-only, part-only and linked part+message must count once"
            );
            assert!(usage.input_complete);
            assert!(usage.output_complete);
            assert!(usage.cost_complete);
            assert!(usage.has_observed_usage());
        }
    }

    #[test]
    fn stream_usage_dedupes_same_json_event_id_with_and_without_identity_in_both_orders() {
        let message_with = {
            let mut event = usage_event(Some("msg_shared"), Some(70), Some(10), Some(15));
            event.event_type = "session.step.ended".to_owned();
            event.event_id = Some("evt_msg_shared".to_owned());
            event
        };
        let message_without = {
            let mut event = usage_event(None, Some(70), Some(10), Some(15));
            event.event_type = "session.step.ended".to_owned();
            event.event_id = Some("evt_msg_shared".to_owned());
            event
        };
        let part_with = {
            let mut event = usage_event(None, Some(70), Some(10), Some(15));
            event.event_type = "message.part.updated".to_owned();
            event.event_id = Some("evt_part_shared".to_owned());
            event.part_id = Some("prt_shared".to_owned());
            event
        };
        let part_without = {
            let mut event = usage_event(None, Some(70), Some(10), Some(15));
            event.event_type = "message.part.updated".to_owned();
            event.event_id = Some("evt_part_shared".to_owned());
            event
        };
        let linked_with = {
            let mut event = usage_event(Some("msg_linked"), Some(70), Some(10), Some(15));
            event.event_type = "message.part.updated".to_owned();
            event.event_id = Some("evt_linked_shared".to_owned());
            event.part_id = Some("prt_linked".to_owned());
            event
        };
        let linked_without = {
            let mut event = usage_event(None, Some(70), Some(10), Some(15));
            event.event_type = "message.part.updated".to_owned();
            event.event_id = Some("evt_linked_shared".to_owned());
            event
        };
        for (label, with_identity, without_identity) in [
            ("message", message_with, message_without),
            ("part", part_with, part_without),
            ("message+part", linked_with, linked_without),
        ] {
            for identity_first in [true, false] {
                let mut usage = StreamUsage::default();
                if identity_first {
                    usage.observe(&with_identity);
                    usage.observe(&without_identity);
                } else {
                    usage.observe(&without_identity);
                    usage.observe(&with_identity);
                }
                // Replaying either shape after the alias was established must stay idempotent.
                usage.observe(&with_identity);
                usage.observe(&without_identity);
                assert_eq!(
                    (usage.input_tokens, usage.output_tokens, usage.cost_micros),
                    (Some(70), Some(10), Some(15)),
                    "{label} identity_first={identity_first}: one event id replayed with/without identity must count once"
                );
                assert!(
                    usage.input_complete && usage.output_complete && usage.cost_complete,
                    "{label} identity_first={identity_first}: a single fully reported step is complete"
                );
            }
        }
    }

    #[test]
    fn stream_usage_combines_shared_message_cumulative_updates_and_event_id_aliases() {
        let message_with = |event_id: &str, input: u64, output: u64, cost: u64| {
            let mut event = usage_event(Some("msg_shared"), Some(input), Some(output), Some(cost));
            event.event_type = "session.step.ended".to_owned();
            event.event_id = Some(event_id.to_owned());
            event
        };
        let message_without = |event_id: &str, input: u64, output: u64, cost: u64| {
            let mut event = usage_event(None, Some(input), Some(output), Some(cost));
            event.event_type = "session.step.ended".to_owned();
            event.event_id = Some(event_id.to_owned());
            event
        };
        let part_with = |part_id: &str, event_id: &str, input: u64, output: u64, cost: u64| {
            let mut event = usage_event(Some("msg_shared"), Some(input), Some(output), Some(cost));
            event.event_type = "message.part.updated".to_owned();
            event.part_id = Some(part_id.to_owned());
            event.event_id = Some(event_id.to_owned());
            event
        };
        let part_without = |event_id: &str, input: u64, output: u64, cost: u64| {
            let mut event = usage_event(None, Some(input), Some(output), Some(cost));
            event.event_type = "message.part.updated".to_owned();
            event.event_id = Some(event_id.to_owned());
            event
        };
        let part_only = |part_id: &str, event_id: &str, input: u64, output: u64, cost: u64| {
            let mut event = part_with(part_id, event_id, input, output, cost);
            event.message_id = None;
            event
        };
        for message_first in [true, false] {
            for identity_first in [true, false] {
                let early_with = message_with("evt_early", 70, 10, 15);
                let early_without = message_without("evt_early", 70, 10, 15);
                let full_with = message_with("evt_full", 140, 20, 30);
                let full_without = message_without("evt_full", 140, 20, 30);
                let step_a_with = message_with("evt_step_a", 70, 10, 15);
                let step_a_without = message_without("evt_step_a", 70, 10, 15);
                let step_a_part_only = part_only("prt_shared_a", "evt_step_a", 70, 10, 15);
                let step_a_part_with = part_with("prt_shared_a", "evt_step_a", 70, 10, 15);
                let part_b_with = part_with("prt_shared_b", "evt_part_b", 70, 10, 15);
                let part_b_without = part_without("evt_part_b", 70, 10, 15);
                let pairs = if message_first {
                    vec![
                        (early_with.clone(), early_without.clone()),
                        (step_a_with.clone(), step_a_without.clone()),
                        (full_with.clone(), full_without.clone()),
                        (part_b_with.clone(), part_b_without.clone()),
                        (step_a_part_only.clone(), step_a_without.clone()),
                        (step_a_part_with.clone(), step_a_without.clone()),
                        (part_b_with.clone(), part_b_without.clone()),
                        (full_with.clone(), full_without.clone()),
                        (step_a_part_with, step_a_without),
                    ]
                } else {
                    vec![
                        (part_b_with.clone(), part_b_without.clone()),
                        (step_a_with.clone(), step_a_without.clone()),
                        (full_with.clone(), full_without.clone()),
                        (step_a_part_only.clone(), step_a_without.clone()),
                        (early_with, early_without),
                        (part_b_with, part_b_without),
                        (step_a_part_with.clone(), step_a_without.clone()),
                        (step_a_part_with, step_a_without),
                        (full_with, full_without),
                    ]
                };
                let mut usage = StreamUsage::default();
                for (with_identity, without_identity) in pairs {
                    if identity_first {
                        usage.observe(&with_identity);
                        usage.observe(&without_identity);
                    } else {
                        usage.observe(&without_identity);
                        usage.observe(&with_identity);
                    }
                }
                assert_eq!(
                    (usage.input_tokens, usage.output_tokens, usage.cost_micros),
                    (Some(140), Some(20), Some(30)),
                    "message_first={message_first} identity_first={identity_first}: shared cumulative message updates, message-only step replayed with its part id after an intervening update, distinct part sharing the message and event-id aliases must settle 140/20/30 once"
                );
                assert!(usage.input_complete);
                assert!(usage.output_complete);
                assert!(usage.cost_complete);
            }
        }
    }

    #[test]
    fn stream_usage_combines_shared_message_cumulative_updates_and_all_event_id_aliases() {
        let message_with = |event_id: &str, input: u64, output: u64, cost: u64| {
            let mut event = usage_event(Some("msg_shared"), Some(input), Some(output), Some(cost));
            event.event_id = Some(event_id.to_owned());
            event
        };
        let message_without = |event_id: &str, input: u64, output: u64, cost: u64| {
            let mut event = usage_event(None, Some(input), Some(output), Some(cost));
            event.event_id = Some(event_id.to_owned());
            event
        };
        let part_with = |part_id: &str, event_id: &str, input: u64, output: u64, cost: u64| {
            let mut event = usage_event(Some("msg_shared"), Some(input), Some(output), Some(cost));
            event.event_type = "message.part.updated".to_owned();
            event.part_id = Some(part_id.to_owned());
            event.event_id = Some(event_id.to_owned());
            event
        };
        let part_without = |event_id: &str, input: u64, output: u64, cost: u64| {
            let mut event = usage_event(None, Some(input), Some(output), Some(cost));
            event.event_type = "message.part.updated".to_owned();
            event.event_id = Some(event_id.to_owned());
            event
        };
        // The existing shared-message cumulative-update scenario (early/full message totals plus
        // two distinct parts sharing one message) combined with event-id aliases for every event,
        // including the cumulative `message.updated` updates themselves. Both message/parts and
        // with/without-identity delivery orders must settle exactly one 140/20/30 consumption.
        for message_first in [true, false] {
            for identity_first in [true, false] {
                let a = (
                    message_with("evt_early", 70, 10, 15),
                    message_without("evt_early", 70, 10, 15),
                );
                let b = (
                    part_with("prt_shared_a", "evt_part_a", 70, 10, 15),
                    part_without("evt_part_a", 70, 10, 15),
                );
                let c = (
                    message_with("evt_full", 140, 20, 30),
                    message_without("evt_full", 140, 20, 30),
                );
                let d = (
                    part_with("prt_shared_b", "evt_part_b", 70, 10, 15),
                    part_without("evt_part_b", 70, 10, 15),
                );
                let order = if message_first {
                    vec![a.clone(), b.clone(), c.clone(), d.clone(), a, c, b, d]
                } else {
                    vec![b.clone(), d.clone(), c.clone(), a.clone(), d, b, a, c]
                };
                let mut usage = StreamUsage::default();
                for (with_identity, without_identity) in order {
                    if identity_first {
                        usage.observe(&with_identity);
                        usage.observe(&without_identity);
                    } else {
                        usage.observe(&without_identity);
                        usage.observe(&with_identity);
                    }
                }
                assert_eq!(
                    (usage.input_tokens, usage.output_tokens, usage.cost_micros),
                    (Some(140), Some(20), Some(30)),
                    "message_first={message_first} identity_first={identity_first}: shared-message cumulative updates, distinct parts and every event-id alias must settle 140/20/30 once"
                );
                assert!(
                    usage.input_complete && usage.output_complete && usage.cost_complete,
                    "message_first={message_first} identity_first={identity_first}: every counter is fully known after aliases"
                );
            }
        }
    }

    #[test]
    fn stream_usage_combines_legacy_shared_message_updates_and_event_id_aliases() {
        let early = usage_event(Some("msg_shared"), Some(70), Some(10), Some(15));
        let full = usage_event(Some("msg_shared"), Some(140), Some(20), Some(30));
        let part_with = |part_id: &str,
                         event_id: &str,
                         input: Option<u64>,
                         output: Option<u64>,
                         cost: Option<u64>| {
            let mut event = usage_event(Some("msg_shared"), input, output, cost);
            event.event_type = "message.part.updated".to_owned();
            event.part_id = Some(part_id.to_owned());
            event.event_id = Some(event_id.to_owned());
            event
        };
        let part_without =
            |event_id: &str, input: Option<u64>, output: Option<u64>, cost: Option<u64>| {
                let mut event = usage_event(None, input, output, cost);
                event.event_type = "message.part.updated".to_owned();
                event.event_id = Some(event_id.to_owned());
                event
            };
        // A legacy `message.updated` event replayed without its message identity keeps the same
        // JSON event id and must link back to the step cell even when counters are split
        // across the identity-bearing and identity-less deliveries.
        let stripped_message_alias = |event_id: &str, cost: Option<u64>| {
            let mut event = usage_event(None, None, None, cost);
            event.event_type = "message.updated".to_owned();
            event.event_id = Some(event_id.to_owned());
            event
        };
        let a_with = part_with("prt_shared_a", "evt_step_a", Some(70), Some(10), None);
        let a_without = stripped_message_alias("evt_step_a", Some(15));
        let b_with = part_with("prt_shared_b", "evt_part_b", Some(70), Some(10), Some(15));
        let b_without = part_without("evt_part_b", Some(70), Some(10), Some(15));
        for message_first in [true, false] {
            for identity_first in [true, false] {
                let pairs = if message_first {
                    vec![
                        (early.clone(), early.clone()),
                        (a_with.clone(), a_without.clone()),
                        (full.clone(), full.clone()),
                        (b_with.clone(), b_without.clone()),
                        (a_with.clone(), a_without.clone()),
                        (full.clone(), full.clone()),
                    ]
                } else {
                    vec![
                        (b_with.clone(), b_without.clone()),
                        (a_with.clone(), a_without.clone()),
                        (full.clone(), full.clone()),
                        (early.clone(), early.clone()),
                        (b_with.clone(), b_without.clone()),
                        (a_with.clone(), a_without.clone()),
                    ]
                };
                let mut usage = StreamUsage::default();
                for (with_identity, without_identity) in pairs {
                    if identity_first {
                        usage.observe(&with_identity);
                        usage.observe(&without_identity);
                    } else {
                        usage.observe(&without_identity);
                        usage.observe(&with_identity);
                    }
                }
                assert_eq!(
                    (usage.input_tokens, usage.output_tokens, usage.cost_micros),
                    (Some(140), Some(20), Some(30)),
                    "message_first={message_first} identity_first={identity_first}: legacy cumulative message updates, distinct parts sharing the message and event-id aliases with split counters must settle 140/20/30 once"
                );
                assert!(
                    usage.input_complete && usage.output_complete && usage.cost_complete,
                    "message_first={message_first} identity_first={identity_first}: complementary counters across the identity-less legacy replay must complete the part step"
                );
            }
        }
    }

    #[test]
    fn stream_usage_complementary_and_missing_counters_across_identity_changing_replays() {
        let message_only =
            |event_id: &str, input: Option<u64>, output: Option<u64>, cost: Option<u64>| {
                let mut event = usage_event(Some("msg_shared"), input, output, cost);
                event.event_type = "session.step.ended".to_owned();
                event.event_id = Some(event_id.to_owned());
                event
            };
        let linked_with = |part_id: &str,
                           event_id: &str,
                           input: Option<u64>,
                           output: Option<u64>,
                           cost: Option<u64>| {
            let mut event = usage_event(Some("msg_shared"), input, output, cost);
            event.event_type = "message.part.updated".to_owned();
            event.part_id = Some(part_id.to_owned());
            event.event_id = Some(event_id.to_owned());
            event
        };
        let part_only = |part_id: &str,
                         event_id: &str,
                         input: Option<u64>,
                         output: Option<u64>,
                         cost: Option<u64>| {
            let mut event = usage_event(None, input, output, cost);
            event.event_type = "message.part.updated".to_owned();
            event.part_id = Some(part_id.to_owned());
            event.event_id = Some(event_id.to_owned());
            event
        };
        let without_identity =
            |event_id: &str, input: Option<u64>, output: Option<u64>, cost: Option<u64>| {
                let mut event = usage_event(None, input, output, cost);
                event.event_type = "session.step.ended".to_owned();
                event.event_id = Some(event_id.to_owned());
                event
            };

        // One distinct part A reports complementary counters across identity-changing replays
        // (linked part+message / message-only / part-only / plain) while a second distinct part B
        // shares the same message id. Missing counters on a replay must neither erase nor double
        // count known consumption.
        let scenarios = [
            (
                "linked-complementary",
                linked_with("prt_shared_a", "evt_a", Some(70), Some(10), None),
                without_identity("evt_a", None, None, Some(15)),
            ),
            (
                "message-to-part-complementary",
                message_only("evt_a", Some(70), Some(10), None),
                part_only("prt_shared_a", "evt_a", None, None, Some(15)),
            ),
            (
                "missing-replay",
                linked_with("prt_shared_a", "evt_a", Some(70), Some(10), Some(15)),
                without_identity("evt_a", None, None, None),
            ),
        ];
        for (label, with_identity, without) in scenarios {
            let part_b_with = linked_with("prt_shared_b", "evt_b", Some(70), Some(10), Some(15));
            let part_b_without = without_identity("evt_b", Some(70), Some(10), Some(15));
            for identity_first in [true, false] {
                for part_a_first in [true, false] {
                    let mut usage = StreamUsage::default();
                    let mut a_events = if identity_first {
                        vec![with_identity.clone(), without.clone()]
                    } else {
                        vec![without.clone(), with_identity.clone()]
                    };
                    let mut b_events = if identity_first {
                        vec![part_b_with.clone(), part_b_without.clone()]
                    } else {
                        vec![part_b_without.clone(), part_b_with.clone()]
                    };
                    let events = if part_a_first {
                        a_events.extend(b_events);
                        a_events
                    } else {
                        b_events.extend(a_events);
                        b_events
                    };
                    for event in &events {
                        usage.observe(event);
                    }
                    assert_eq!(
                        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
                        (Some(140), Some(20), Some(30)),
                        "{label} identity_first={identity_first} part_a_first={part_a_first}: complementary or missing counters across identity-changing replays alongside a distinct part sharing the message must settle 140/20/30 once"
                    );
                    assert!(
                        usage.input_complete && usage.output_complete && usage.cost_complete,
                        "{label} identity_first={identity_first} part_a_first={part_a_first}: complementary counters across one event id must complete all counters"
                    );
                }
            }
        }
    }

    #[test]
    fn stream_usage_merges_message_update_and_step_part_for_same_message_once() {
        let part_event = {
            let mut event = usage_event(Some("msg_same"), Some(70), Some(10), Some(15));
            event.event_type = "message.part.updated".to_owned();
            event.part_id = Some("prt_same".to_owned());
            event
        };
        let message_event = usage_event(Some("msg_same"), Some(70), Some(10), Some(15));

        let mut message_first = StreamUsage::default();
        message_first.observe(&message_event);
        message_first.observe(&part_event);
        assert_eq!(
            (
                message_first.input_tokens,
                message_first.output_tokens,
                message_first.cost_micros
            ),
            (Some(70), Some(10), Some(15))
        );
        assert!(
            message_first.input_complete
                && message_first.output_complete
                && message_first.cost_complete
        );

        let mut part_first = StreamUsage::default();
        part_first.observe(&part_event);
        part_first.observe(&message_event);
        assert_eq!(
            (
                part_first.input_tokens,
                part_first.output_tokens,
                part_first.cost_micros
            ),
            (Some(70), Some(10), Some(15))
        );
    }

    #[test]
    fn stream_usage_distinct_parts_sharing_message_id_with_replayed_updates_settle_once() {
        let part_event = |part_id: &str, message_id: &str, input: u64, output: u64, cost: u64| {
            let mut event = usage_event(Some(message_id), Some(input), Some(output), Some(cost));
            event.event_type = "message.part.updated".to_owned();
            event.part_id = Some(part_id.to_owned());
            event
        };
        let message_event = |input: u64, output: u64, cost: u64| {
            usage_event(Some("msg_shared"), Some(input), Some(output), Some(cost))
        };

        // Two distinct step-finish parts share one message id and each contributes 70/10/15.
        // Repeated cumulative message.updated snapshots (including out-of-order/stale replay and
        // replay after the parts) report the whole message total 140/20/30. The message aggregate
        // and the sum of its distinct parts describe the same billed calls, so the larger value
        // must be used instead of adding them (which would double count to 210/30/45).
        for order in ["message-first", "parts-first"] {
            let mut usage = StreamUsage::default();
            let part_a = part_event("prt_shared_a", "msg_shared", 70, 10, 15);
            let part_b = part_event("prt_shared_b", "msg_shared", 70, 10, 15);
            let early = message_event(70, 10, 15);
            let full = message_event(140, 20, 30);
            let events = if order == "message-first" {
                vec![
                    early.clone(),
                    part_a.clone(),
                    full.clone(),
                    part_b.clone(),
                    part_a.clone(),
                    early.clone(),
                    full.clone(),
                    part_b.clone(),
                ]
            } else {
                vec![
                    part_a.clone(),
                    part_b.clone(),
                    early.clone(),
                    full.clone(),
                    part_b.clone(),
                    early.clone(),
                    full.clone(),
                    part_a.clone(),
                ]
            };
            for event in &events {
                usage.observe(event);
            }
            assert_eq!(
                (usage.input_tokens, usage.output_tokens, usage.cost_micros),
                (Some(140), Some(20), Some(30)),
                "{order}: distinct parts and replayed message updates must not double count"
            );
            assert!(usage.input_complete);
            assert!(usage.output_complete);
            assert!(usage.cost_complete);
            assert!(usage.has_observed_usage());
        }
    }

    #[test]
    fn stream_usage_snapshot_never_completes_subsequent_unreported_step() {
        // A stale snapshot captured before a subsequent unreported completed step must retain its
        // known subtotal but cannot mark the counter complete.
        let mut stale = StreamUsage::default();
        stale.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        stale.observe(&usage_event(None, Some(100), Some(20), Some(60)));
        stale.observe(&usage_event(Some("step-2"), None, None, None));
        assert_eq!(stale.input_tokens, Some(100));
        assert_eq!(stale.output_tokens, Some(20));
        assert_eq!(stale.cost_micros, Some(60));
        assert!(!stale.input_complete);
        assert!(!stale.output_complete);
        assert!(!stale.cost_complete);

        // An explicit-zero snapshot is still a known subtotal, but an observed unreported step
        // keeps completeness false for every counter.
        for snapshot_first in [true, false] {
            let mut explicit_zero = StreamUsage::default();
            if snapshot_first {
                explicit_zero.observe(&usage_event(None, Some(0), Some(0), Some(0)));
                explicit_zero.observe(&usage_event(Some("step-1"), None, None, None));
            } else {
                explicit_zero.observe(&usage_event(Some("step-1"), None, None, None));
                explicit_zero.observe(&usage_event(None, Some(0), Some(0), Some(0)));
            }
            assert_eq!(explicit_zero.input_tokens, Some(0));
            assert_eq!(explicit_zero.output_tokens, Some(0));
            assert_eq!(explicit_zero.cost_micros, Some(0));
            assert!(!explicit_zero.input_complete);
            assert!(!explicit_zero.output_complete);
            assert!(!explicit_zero.cost_complete);
            assert!(!explicit_zero.usage_info().tokens_complete());
        }

        // An explicit-zero snapshot with no per-step observations is a complete known zero.
        let mut complete_zero = StreamUsage::default();
        complete_zero.observe(&usage_event(None, Some(0), Some(0), Some(0)));
        assert_eq!(complete_zero.input_tokens, Some(0));
        assert_eq!(complete_zero.cost_micros, Some(0));
        assert!(complete_zero.input_complete);
        assert!(complete_zero.output_complete);
        assert!(complete_zero.cost_complete);
    }

    #[test]
    fn stream_usage_stale_cumulative_replay_never_lowers_known_counter() {
        let mut usage = StreamUsage::default();
        usage.observe(&usage_event(Some("step-1"), Some(120), Some(25), Some(70)));
        // Out-of-order replay of an older cumulative update for the same step must not lose the
        // newer known consumption subtotal.
        usage.observe(&usage_event(Some("step-1"), Some(100), Some(20), Some(60)));
        usage.observe(&usage_event(None, Some(140), Some(30), Some(90)));
        // Replayed older session snapshot must not lower the cumulative snapshot either.
        usage.observe(&usage_event(None, Some(100), Some(20), Some(60)));
        assert_eq!(usage.input_tokens, Some(140));
        assert_eq!(usage.output_tokens, Some(30));
        assert_eq!(usage.cost_micros, Some(90));
        assert!(usage.input_complete);
        assert!(usage.output_complete);
        assert!(usage.cost_complete);
    }

    #[test]
    fn stream_usage_tracks_known_partial_subtotals_and_incomplete_observation() {
        let mut usage = StreamUsage::default();
        usage.observe(&usage_event(Some("step-1"), Some(100), None, Some(60)));
        usage.observe(&usage_event(Some("step-2"), None, Some(10), None));
        assert_eq!(usage.input_tokens, Some(100));
        assert_eq!(usage.output_tokens, Some(10));
        assert_eq!(usage.cost_micros, Some(60));
        assert!(!usage.input_complete);
        assert!(!usage.output_complete);
        assert!(!usage.cost_complete);
        assert!(!usage.is_empty());
        assert!(usage.has_observed_usage());

        let mut unknown = StreamUsage::default();
        unknown.observe(&usage_event(Some("step-1"), None, None, None));
        assert!(unknown.is_empty());
        assert!(unknown.has_observed_usage());
        assert!(!unknown.input_complete && !unknown.output_complete && !unknown.cost_complete);
    }
}

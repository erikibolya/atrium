//! Mapping from raw `OpenCode` JSON/SSE events to bounded, redacted Atrium adapter events.
//!
//! Unknown event types and malformed/partial fields are tolerated and never panic. Only events
//! attributable to the expected session are mapped; every string is redacted and byte-capped so
//! events can never carry raw prompts, secrets or unbounded chains.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::redact::Redactor;

/// Coarse kind of one mapped `OpenCode` event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenCodeEventKind {
    /// Session lifecycle (`session.created`, `session.updated`).
    Session,
    /// Session status/progress update.
    Status,
    /// Assistant text output.
    Text,
    /// Assistant reasoning/thinking output.
    Reasoning,
    /// Tool call update.
    Tool,
    /// Permission prompt/resolution.
    Permission,
    /// Token/cost usage update.
    Usage,
    /// Agent/session error.
    Error,
    /// Session became idle.
    Idle,
    /// Unknown/unrecognized event type (bounded and tolerated).
    Unknown,
}

/// One bounded, redacted event produced by the adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenCodeEvent {
    /// Coarse event kind.
    pub kind: OpenCodeEventKind,
    /// Raw `OpenCode` event type, redacted and bounded.
    pub event_type: String,
    /// Session id when present.
    pub session_id: Option<String>,
    /// Bounded, redacted text excerpt (assistant text, reasoning, note, ...).
    pub text: Option<String>,
    /// Tool name for tool/permission events.
    pub tool_name: Option<String>,
    /// Tool status (`running`, `completed`, `error`, `waiting`, ...).
    pub tool_status: Option<String>,
    /// Transport/event id from an explicit SSE `id:` field or the JSON envelope `id` when
    /// present (used for replay deduplication of completed steps that omit message/part
    /// identities).
    pub event_id: Option<String>,
    /// Message id when present.
    pub message_id: Option<String>,
    /// Part id for message-part events when present (for example a `step-finish` part).
    pub part_id: Option<String>,
    /// Input tokens when this event reported usage.
    pub input_tokens: Option<u64>,
    /// Output tokens when this event reported usage.
    pub output_tokens: Option<u64>,
    /// Cost in integer micro-units when this event reported usage.
    pub cost_micros: Option<u64>,
    /// Error code/type for error events.
    pub error_code: Option<String>,
    /// True when any string field was truncated to its cap.
    pub truncated: bool,
}

/// Terminal signal observed on the event stream for the expected session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TerminalSignal {
    /// Session became idle normally.
    Idle,
    /// Session reported an agent-level error.
    Error {
        /// Redacted, bounded error code/type.
        code: Option<String>,
        /// Redacted, bounded message.
        message: String,
    },
    /// Session was deleted while the prompt was in flight.
    Deleted,
}

/// One mapped event with an optional terminal signal.
#[derive(Debug, Clone)]
pub(crate) struct MappedEvent {
    pub(crate) event: OpenCodeEvent,
    pub(crate) terminal: Option<TerminalSignal>,
}

/// Maps one SSE event payload to a bounded adapter event.
///
/// Returns `None` for events that are malformed JSON, belong to a different session or carry
/// no usable event type. Unknown JSON event types still produce a bounded [`OpenCodeEventKind::Unknown`]
/// event so progress is observable without failing the run.
#[cfg(test)]
pub(crate) fn map_event(
    sse_event_type: Option<&str>,
    data: &str,
    expected_session: Option<&str>,
    redactor: &Redactor,
    max_text_bytes: usize,
) -> Option<MappedEvent> {
    map_event_with_transport_id(
        sse_event_type,
        data,
        None,
        expected_session,
        redactor,
        max_text_bytes,
    )
}

/// Maps one SSE event with an optional explicit transport `id:` field. Inherited SSE last-event
/// ids are deliberately not passed here: they are position markers, not per-event identities, and
/// must never collapse distinct billed steps.
#[allow(clippy::too_many_lines)]
pub(crate) fn map_event_with_transport_id(
    sse_event_type: Option<&str>,
    data: &str,
    transport_event_id: Option<&str>,
    expected_session: Option<&str>,
    redactor: &Redactor,
    max_text_bytes: usize,
) -> Option<MappedEvent> {
    let Ok(root) = serde_json::from_str::<Value>(data) else {
        return None;
    };
    let root_object = root.as_object()?;

    let raw_type = root_object
        .get("type")
        .and_then(Value::as_str)
        .or(sse_event_type.filter(|value| *value != "message"))
        .unwrap_or("message");
    if raw_type.is_empty() {
        return None;
    }
    let (event_type, mut truncated) = bound(redactor, raw_type, 160);
    // A JSON event envelope `id` is the semantic event identity and wins over the SSE transport
    // id: replaying the same JSON event under different explicit SSE `id:` values must still
    // deduplicate. The explicit transport id is only a fallback when the JSON payload carries no
    // event id at all.
    let event_id = read_string(root_object, &["id", "eventID", "eventId"])
        .or_else(|| {
            transport_event_id
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        })
        .map(|value| {
            let (value, was_truncated) = bound(redactor, &value, 256);
            truncated |= was_truncated;
            value
        });

    let properties = root_object
        .get("properties")
        .filter(|value| value.is_object())
        .or_else(|| root_object.get("data").filter(|value| value.is_object()))
        .unwrap_or(&root);
    let properties_object = properties.as_object();

    let mut session_id = extract_session_id(properties).or_else(|| extract_session_id(&root));
    if session_id.is_none()
        && let Some(info) = properties_object
            .and_then(|object| object.get("info"))
            .and_then(Value::as_object)
    {
        session_id = read_string(info, &["id", "sessionID", "sessionId"]);
    }
    if let (Some(expected), Some(actual)) = (expected_session, session_id.as_deref()) {
        if actual != expected {
            return None;
        }
    } else if expected_session.is_some() && session_id.is_none() {
        // Cannot attribute a session-scoped event that carries no session id.
        return None;
    }

    let session_id = session_id.map(|value| bound(redactor, &value, 256));
    if let Some((_, was_truncated)) = &session_id {
        truncated |= *was_truncated;
    }
    let session_id = session_id.map(|(value, _)| value);

    let mut event = OpenCodeEvent {
        kind: OpenCodeEventKind::Unknown,
        event_type,
        session_id,
        text: None,
        tool_name: None,
        tool_status: None,
        event_id,
        message_id: None,
        part_id: None,
        input_tokens: None,
        output_tokens: None,
        cost_micros: None,
        error_code: None,
        truncated: false,
    };
    let mut terminal = None;
    match raw_type {
        "session.created" | "session.updated" => {
            event.kind = OpenCodeEventKind::Session;
            let info = properties_object
                .and_then(|object| object.get("info").or_else(|| object.get("session")))
                .unwrap_or(properties);
            assign_text(
                &mut event,
                info.get("title").and_then(Value::as_str),
                redactor,
                max_text_bytes,
                &mut truncated,
            );
        }
        "session.deleted" => {
            event.kind = OpenCodeEventKind::Status;
            terminal = Some(TerminalSignal::Deleted);
        }
        "session.status" => {
            let status = read_status(properties).or_else(|| {
                properties_object
                    .and_then(|object| object.get("info"))
                    .and_then(read_status)
            });
            event.kind = OpenCodeEventKind::Status;
            render_status(properties, &mut event, redactor, &mut truncated);
            match status.as_deref() {
                Some(status) if status.eq_ignore_ascii_case("idle") => {
                    event.kind = OpenCodeEventKind::Idle;
                    terminal = Some(TerminalSignal::Idle);
                }
                Some(status)
                    if status.eq_ignore_ascii_case("error")
                        || status.eq_ignore_ascii_case("failed") =>
                {
                    event.kind = OpenCodeEventKind::Error;
                    let (code, message) = error_details(properties, redactor, max_text_bytes);
                    event.error_code.clone_from(&code);
                    event.text = Some(message.clone());
                    terminal = Some(TerminalSignal::Error { code, message });
                }
                _ => {}
            }
        }
        "session.idle" | "session.execution.succeeded" => {
            event.kind = OpenCodeEventKind::Idle;
            terminal = Some(TerminalSignal::Idle);
        }
        "session.execution.failed" => {
            event.kind = OpenCodeEventKind::Error;
            let (code, message) = error_details(properties, redactor, max_text_bytes);
            let code = code.or_else(|| Some("session_execution_failed".to_owned()));
            let message = if message == "OpenCode session reported an error" {
                "OpenCode session execution failed".to_owned()
            } else {
                message
            };
            event.error_code.clone_from(&code);
            event.text = Some(message.clone());
            terminal = Some(TerminalSignal::Error { code, message });
        }
        "session.execution.interrupted" => {
            event.kind = OpenCodeEventKind::Error;
            let code = Some("session_execution_interrupted".to_owned());
            let message = "OpenCode session execution was interrupted".to_owned();
            event.error_code.clone_from(&code);
            event.text = Some(message.clone());
            terminal = Some(TerminalSignal::Error { code, message });
        }
        "session.text.started" | "session.text.delta" | "session.text.ended" => {
            event.kind = OpenCodeEventKind::Text;
            let message_id = properties_object.and_then(|object| {
                read_string(object, &["assistantMessageID", "messageID", "messageId"])
            });
            assign_message_id(&mut event, message_id, redactor, &mut truncated);
            let text = properties_object.and_then(|object| {
                read_string(object, &["delta", "text"]).or_else(|| {
                    object
                        .get("content")
                        .and_then(Value::as_array)
                        .and_then(|parts| {
                            parts.iter().find_map(|part| {
                                (part.get("type").and_then(Value::as_str) == Some("text"))
                                    .then(|| part.get("text").and_then(Value::as_str))
                                    .flatten()
                                    .map(str::to_owned)
                            })
                        })
                })
            });
            assign_text(
                &mut event,
                text.as_deref(),
                redactor,
                max_text_bytes,
                &mut truncated,
            );
        }
        "session.reasoning.started" | "session.reasoning.delta" | "session.reasoning.ended" => {
            event.kind = OpenCodeEventKind::Reasoning;
            let message_id = properties_object.and_then(|object| {
                read_string(object, &["assistantMessageID", "messageID", "messageId"])
            });
            assign_message_id(&mut event, message_id, redactor, &mut truncated);
            let text = properties_object.and_then(|object| read_string(object, &["delta", "text"]));
            assign_text(
                &mut event,
                text.as_deref(),
                redactor,
                max_text_bytes,
                &mut truncated,
            );
        }
        "session.tool.called"
        | "session.tool.durable"
        | "session.tool.progress"
        | "session.tool.success"
        | "session.tool.failed" => {
            event.kind = OpenCodeEventKind::Tool;
            let message_id = properties_object.and_then(|object| {
                read_string(object, &["assistantMessageID", "messageID", "messageId"])
            });
            assign_message_id(&mut event, message_id, redactor, &mut truncated);
            if let Some(object) = properties_object {
                if let Some(name) = read_string(object, &["tool", "name", "toolName"]) {
                    let (name, was_truncated) = bound(redactor, &name, 128);
                    truncated |= was_truncated;
                    event.tool_name = Some(name);
                }
                if let Some(status) = read_string(object, &["status", "state"]) {
                    let (status, was_truncated) = bound(redactor, &status, 64);
                    truncated |= was_truncated;
                    event.tool_status = Some(status);
                } else {
                    event.tool_status = Some(
                        match raw_type {
                            "session.tool.called" => "called",
                            "session.tool.durable" | "session.tool.progress" => "running",
                            "session.tool.success" => "completed",
                            "session.tool.failed" => "error",
                            _ => "unknown",
                        }
                        .to_owned(),
                    );
                }
                let output = read_string(object, &["output", "result", "error", "delta"]);
                assign_text(
                    &mut event,
                    output.as_deref(),
                    redactor,
                    max_text_bytes,
                    &mut truncated,
                );
            }
        }
        "session.step.ended" | "session.usage.updated" => {
            let message_id = properties_object.and_then(|object| {
                read_string(object, &["assistantMessageID", "messageID", "messageId"])
            });
            assign_message_id(&mut event, message_id, redactor, &mut truncated);
            let info = properties_object.and_then(|object| object.get("info"));
            let part = properties_object
                .and_then(|object| object.get("part"))
                .or_else(|| root_object.get("part"));
            let message = properties_object
                .and_then(|object| object.get("message"))
                .or_else(|| root_object.get("message"));
            if let Some((input, output, cost)) = read_usage_across(
                [Some(properties), info, part, message]
                    .into_iter()
                    .flatten(),
            ) {
                event.kind = OpenCodeEventKind::Usage;
                event.input_tokens = input;
                event.output_tokens = output;
                event.cost_micros = cost;
            } else if raw_type == "session.step.ended" {
                // A completed-step event without any usage fields is still an observed billed
                // step whose counters are unreported. Keep it as a Usage observation with all
                // counters missing so completeness flags stay false instead of dropping the step.
                event.kind = OpenCodeEventKind::Usage;
            }
        }
        "session.error" | "error" => {
            event.kind = OpenCodeEventKind::Error;
            let (code, message) = error_details(properties, redactor, max_text_bytes);
            event.error_code.clone_from(&code);
            event.text = Some(message.clone());
            terminal = Some(TerminalSignal::Error { code, message });
        }
        "message.part.updated" => {
            let part = properties_object
                .and_then(|object| object.get("part").or_else(|| object.get("delta")))
                .and_then(Value::as_object)
                .or(properties_object);
            if let Some(part) = part {
                let message_id = read_string(part, &["messageID", "messageId"]).or_else(|| {
                    properties_object
                        .and_then(|object| read_string(object, &["messageID", "messageId"]))
                });
                assign_message_id(&mut event, message_id, redactor, &mut truncated);
                let part_id = read_string(part, &["id", "partID", "partId"]).or_else(|| {
                    properties_object.and_then(|object| read_string(object, &["partID", "partId"]))
                });
                assign_part_id(&mut event, part_id, redactor, &mut truncated);
                match part.get("type").and_then(Value::as_str).unwrap_or("") {
                    "text" => {
                        event.kind = OpenCodeEventKind::Text;
                        let text = part.get("text").and_then(Value::as_str).or_else(|| {
                            properties_object
                                .and_then(|object| object.get("delta").and_then(Value::as_str))
                        });
                        assign_text(&mut event, text, redactor, max_text_bytes, &mut truncated);
                    }
                    "reasoning" | "thinking" => {
                        event.kind = OpenCodeEventKind::Reasoning;
                        assign_text(
                            &mut event,
                            part.get("text").and_then(Value::as_str),
                            redactor,
                            max_text_bytes,
                            &mut truncated,
                        );
                    }
                    "tool" => {
                        event.kind = OpenCodeEventKind::Tool;
                        let state = part.get("state").and_then(Value::as_object);
                        let tool_name = read_string(part, &["tool", "name"])
                            .or_else(|| state.and_then(|state| read_string(state, &["title"])));
                        event.tool_name = tool_name.map(|name| {
                            let (name, was_truncated) = bound(redactor, &name, 128);
                            truncated |= was_truncated;
                            name
                        });
                        let status = state
                            .and_then(|state| read_string(state, &["status"]))
                            .or_else(|| read_string(part, &["status"]));
                        event.tool_status = status.map(|status| {
                            let (status, was_truncated) = bound(redactor, &status, 64);
                            truncated |= was_truncated;
                            status
                        });
                        let output = state
                            .and_then(|state| state.get("output"))
                            .and_then(Value::as_str);
                        assign_text(&mut event, output, redactor, max_text_bytes, &mut truncated);
                    }
                    "step-finish" => {
                        // Even a completed-step part with no usage fields is an observed billed
                        // step; map it as Usage with missing counters so completeness stays false
                        // instead of treating it as an unrelated unknown event.
                        event.kind = OpenCodeEventKind::Usage;
                        let info = properties_object
                            .and_then(|object| object.get("info"))
                            .and_then(Value::as_object);
                        let usage_maps =
                            [Some(part), properties_object, info].into_iter().flatten();
                        if let Some((input, output, cost)) = read_usage_maps(usage_maps) {
                            event.input_tokens = input;
                            event.output_tokens = output;
                            event.cost_micros = cost;
                        }
                    }
                    _ => {
                        event.kind = OpenCodeEventKind::Unknown;
                    }
                }
            }
        }
        "message.part.delta" => {
            let field = properties_object
                .and_then(|object| object.get("field"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let delta = properties_object
                .and_then(|object| object.get("delta"))
                .and_then(Value::as_str);
            event.kind = match field {
                "text" => OpenCodeEventKind::Text,
                "reasoning" | "thinking" => OpenCodeEventKind::Reasoning,
                _ => OpenCodeEventKind::Unknown,
            };
            if event.kind != OpenCodeEventKind::Unknown {
                assign_text(&mut event, delta, redactor, max_text_bytes, &mut truncated);
            }
        }
        "message.updated" => {
            let info = properties_object
                .and_then(|object| object.get("info").or_else(|| object.get("message")))
                .unwrap_or(properties);
            let message_id = info
                .as_object()
                .and_then(|object| read_string(object, &["id", "messageID", "messageId"]))
                .or_else(|| {
                    properties_object
                        .and_then(|object| read_string(object, &["messageID", "messageId"]))
                });
            assign_message_id(&mut event, message_id, redactor, &mut truncated);
            let part = properties_object
                .and_then(|object| object.get("part"))
                .or_else(|| root_object.get("part"));
            if let Some((input, output, cost)) =
                read_usage_across([Some(properties), Some(info), part].into_iter().flatten())
            {
                event.kind = OpenCodeEventKind::Usage;
                event.input_tokens = input;
                event.output_tokens = output;
                event.cost_micros = cost;
            }
        }
        "permission.updated" | "permission.asked" | "permission.requested" => {
            event.kind = OpenCodeEventKind::Permission;
            let info = properties_object
                .and_then(|object| object.get("permission"))
                .and_then(Value::as_object)
                .or(properties_object);
            event.tool_status = Some("waiting".to_owned());
            let name = info.and_then(|info| read_string(info, &["title", "tool", "type"]));
            event.tool_name = name.map(|name| {
                let (name, was_truncated) = bound(redactor, &name, 128);
                truncated |= was_truncated;
                name
            });
        }
        "permission.replied" | "permission.resolved" => {
            event.kind = OpenCodeEventKind::Permission;
            event.tool_status = Some("resolved".to_owned());
        }
        "usage" | "session.usage" | "message.usage" => {
            let info = properties_object
                .and_then(|object| object.get("info"))
                .unwrap_or(properties);
            let message_id = properties_object
                .and_then(|object| {
                    read_string(object, &["assistantMessageID", "messageID", "messageId"])
                })
                .or_else(|| {
                    info.as_object()
                        .and_then(|object| read_string(object, &["id", "messageID", "messageId"]))
                });
            assign_message_id(&mut event, message_id, redactor, &mut truncated);
            let part = properties_object
                .and_then(|object| object.get("part"))
                .or_else(|| root_object.get("part"));
            let message = properties_object
                .and_then(|object| object.get("message"))
                .or_else(|| root_object.get("message"));
            if let Some((input, output, cost)) = read_usage_across(
                [Some(properties), Some(info), part, message]
                    .into_iter()
                    .flatten(),
            ) {
                event.kind = OpenCodeEventKind::Usage;
                event.input_tokens = input;
                event.output_tokens = output;
                event.cost_micros = cost;
            }
        }
        _ => {
            event.kind = OpenCodeEventKind::Unknown;
        }
    }

    // Root/session-level usage events can carry semantic identities in nested `part`, `message`
    // or `info` objects instead of at the top of `properties`. Fill any identity not already
    // extracted by the event-type arm so replay deduplication keys on part/message identity before
    // falling back to transport/event ids.
    if matches!(event.kind, OpenCodeEventKind::Usage)
        || matches!(
            raw_type,
            "message.part.updated"
                | "message.updated"
                | "session.step.ended"
                | "session.usage.updated"
                | "usage"
                | "session.usage"
                | "message.usage"
        )
    {
        if event.part_id.is_none() {
            let part_id = nested_part_object(properties_object, root_object)
                .and_then(|part| read_string(part, &["id", "partID", "partId"]))
                .or_else(|| {
                    properties_object.and_then(|object| read_string(object, &["partID", "partId"]))
                })
                .or_else(|| read_string(root_object, &["partID", "partId"]));
            assign_part_id(&mut event, part_id, redactor, &mut truncated);
        }
        if event.message_id.is_none() {
            let from_part = nested_part_object(properties_object, root_object).and_then(|part| {
                read_string(part, &["messageID", "messageId", "assistantMessageID"])
            });
            let from_nested_message = nested_message_objects(properties_object, root_object)
                .into_iter()
                .find_map(|object| {
                    read_string(
                        object,
                        &["id", "messageID", "messageId", "assistantMessageID"],
                    )
                });
            let direct = properties_object
                .and_then(|object| {
                    read_string(object, &["assistantMessageID", "messageID", "messageId"])
                })
                .or_else(|| {
                    read_string(
                        root_object,
                        &["assistantMessageID", "messageID", "messageId"],
                    )
                });
            let message_id = from_part.or(from_nested_message).or(direct);
            assign_message_id(&mut event, message_id, redactor, &mut truncated);
        }
    }

    event.truncated = truncated;
    Some(MappedEvent { event, terminal })
}

fn nested_part_object<'a>(
    properties_object: Option<&'a serde_json::Map<String, Value>>,
    root_object: &'a serde_json::Map<String, Value>,
) -> Option<&'a serde_json::Map<String, Value>> {
    properties_object
        .and_then(|object| object.get("part").or_else(|| object.get("delta")))
        .and_then(Value::as_object)
        .or_else(|| root_object.get("part").and_then(Value::as_object))
}

fn nested_message_objects<'a>(
    properties_object: Option<&'a serde_json::Map<String, Value>>,
    root_object: &'a serde_json::Map<String, Value>,
) -> Vec<&'a serde_json::Map<String, Value>> {
    let mut objects = Vec::new();
    for source in [properties_object, Some(root_object)].into_iter().flatten() {
        for key in ["message", "info"] {
            if let Some(object) = source.get(key).and_then(Value::as_object)
                && !objects.contains(&object)
            {
                objects.push(object);
            }
        }
    }
    objects
}

fn assign_text(
    event: &mut OpenCodeEvent,
    value: Option<&str>,
    redactor: &Redactor,
    max_bytes: usize,
    truncated: &mut bool,
) {
    if let Some(value) = value
        && !value.trim().is_empty()
    {
        let (text, was_truncated) = bound(redactor, value, max_bytes);
        *truncated |= was_truncated;
        event.text = Some(text);
    }
}

fn assign_message_id(
    event: &mut OpenCodeEvent,
    value: Option<String>,
    redactor: &Redactor,
    truncated: &mut bool,
) {
    if let Some(value) = value {
        let (value, was_truncated) = bound(redactor, &value, 256);
        *truncated |= was_truncated;
        event.message_id = Some(value);
    }
}

fn assign_part_id(
    event: &mut OpenCodeEvent,
    value: Option<String>,
    redactor: &Redactor,
    truncated: &mut bool,
) {
    if let Some(value) = value {
        let (value, was_truncated) = bound(redactor, &value, 256);
        *truncated |= was_truncated;
        event.part_id = Some(value);
    }
}

fn bound(redactor: &Redactor, value: &str, max_bytes: usize) -> (String, bool) {
    let redacted = redactor.text(value);
    let truncated = redacted.len() > max_bytes;
    (
        crate::opencode::redact::cap_utf8(&redacted, max_bytes),
        truncated,
    )
}

fn read_status(value: &Value) -> Option<String> {
    let object = value.as_object()?;
    if let Some(status) = object.get("status") {
        if let Some(text) = status.as_str() {
            return Some(text.to_owned());
        }
        if let Some(status_object) = status.as_object() {
            if let Some(text) = status_object.get("type").and_then(Value::as_str) {
                return Some(text.to_owned());
            }
            if let Some(text) = status_object.get("status").and_then(Value::as_str) {
                return Some(text.to_owned());
            }
        }
    }
    if let Some(status) = object.get("state").and_then(Value::as_object)
        && let Some(text) = status.get("status").and_then(Value::as_str)
    {
        return Some(text.to_owned());
    }
    None
}

fn render_status(
    properties: &Value,
    event: &mut OpenCodeEvent,
    redactor: &Redactor,
    truncated: &mut bool,
) {
    if let Some(status) = read_status(properties) {
        let (status, was_truncated) = bound(redactor, &status, 64);
        *truncated |= was_truncated;
        event.tool_status = Some(status);
    }
}

fn extract_session_id(value: &Value) -> Option<String> {
    let object = value.as_object()?;
    for key in ["sessionID", "sessionId", "session_id"] {
        if let Some(text) = object.get(key).and_then(Value::as_str)
            && !text.is_empty()
        {
            return Some(text.to_owned());
        }
    }
    for nested in ["info", "session", "part", "permission"] {
        if let Some(object) = object.get(nested).and_then(Value::as_object) {
            for key in ["sessionID", "sessionId", "session_id", "id"] {
                if let Some(text) = object.get(key).and_then(Value::as_str)
                    && !text.is_empty()
                {
                    return Some(text.to_owned());
                }
            }
        }
    }
    None
}

fn read_string(object: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(text) = object.get(*key).and_then(Value::as_str)
            && !text.is_empty()
        {
            return Some(text.to_owned());
        }
    }
    None
}

fn error_details(
    properties: &Value,
    redactor: &Redactor,
    max_text_bytes: usize,
) -> (Option<String>, String) {
    let error_value = properties
        .as_object()
        .and_then(|object| object.get("error"))
        .unwrap_or(properties);
    let error_object = error_value.as_object();
    let code = error_object.and_then(|object| {
        read_string(object, &["type", "code", "name"]).or_else(|| {
            object
                .get("data")
                .and_then(Value::as_object)
                .and_then(|data| read_string(data, &["type", "code", "name"]))
        })
    });
    let message = error_object
        .and_then(|object| {
            read_string(object, &["message", "detail", "description"]).or_else(|| {
                object
                    .get("data")
                    .and_then(Value::as_object)
                    .and_then(|data| read_string(data, &["message", "detail", "description"]))
            })
        })
        .or_else(|| error_value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "OpenCode session reported an error".to_owned());
    let code = code.map(|code| bound(redactor, &code, 128).0);
    let message = bound(redactor, &message, max_text_bytes).0;
    (code, message)
}

/// Known counters merged field-by-field from one or more event objects.
///
/// Event payloads can carry counters split across `properties`, nested `info` and (for part
/// updates) `part` objects. Each counter independently picks the first reported value instead of
/// discarding the whole object when only one counter is present.
#[derive(Default)]
struct UsageCounters {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cost_micros: Option<u64>,
}

impl UsageCounters {
    fn merge_map(&mut self, object: &serde_json::Map<String, Value>) {
        self.merge_fields(object);
        // Some streamed usage envelopes nest token/cost fields under `usage` (for example
        // `session.step.ended` data carrying `usage.tokens`). Fill any counters still missing
        // from that nested object so the same split root-session shape works on both the stream
        // and final-statistics accounting paths.
        if let Some(usage) = object.get("usage").and_then(Value::as_object) {
            self.merge_fields(usage);
        }
    }

    fn merge_fields(&mut self, object: &serde_json::Map<String, Value>) {
        if self.cost_micros.is_none() {
            self.cost_micros = object
                .get("cost_micros")
                .and_then(cost_micros_to_micros)
                .or_else(|| object.get("cost").and_then(cost_to_micros));
        }
        let tokens = object.get("tokens").and_then(Value::as_object);
        if self.input_tokens.is_none() {
            self.input_tokens = tokens
                .and_then(|tokens| tokens.get("input").and_then(Value::as_u64))
                .or_else(|| object.get("input_tokens").and_then(Value::as_u64));
        }
        if self.output_tokens.is_none() {
            self.output_tokens = tokens
                .and_then(|tokens| tokens.get("output").and_then(Value::as_u64))
                .or_else(|| object.get("output_tokens").and_then(Value::as_u64));
        }
    }

    fn into_usage(self) -> Option<(Option<u64>, Option<u64>, Option<u64>)> {
        (self.cost_micros.is_some() || self.input_tokens.is_some() || self.output_tokens.is_some())
            .then_some((self.input_tokens, self.output_tokens, self.cost_micros))
    }
}

fn read_usage_across<'a>(
    values: impl IntoIterator<Item = &'a Value>,
) -> Option<(Option<u64>, Option<u64>, Option<u64>)> {
    let mut counters = UsageCounters::default();
    for value in values {
        if let Some(object) = value.as_object() {
            counters.merge_map(object);
        }
    }
    counters.into_usage()
}

fn read_usage_maps<'a>(
    objects: impl IntoIterator<Item = &'a serde_json::Map<String, Value>>,
) -> Option<(Option<u64>, Option<u64>, Option<u64>)> {
    let mut counters = UsageCounters::default();
    for object in objects {
        counters.merge_map(object);
    }
    counters.into_usage()
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub(crate) fn cost_to_micros(value: &Value) -> Option<u64> {
    if let Some(integer) = value.as_u64() {
        return integer.checked_mul(1_000_000);
    }
    let number = value.as_f64()?;
    if !number.is_finite() || number < 0.0 {
        return None;
    }
    let micros = (number * 1_000_000.0).round();
    if micros < 0.0 || micros > 9_007_199_254_740_991.0 {
        return None;
    }
    Some(micros as u64)
}

/// Parses a cost already expressed directly in micro-units (`cost_micros` streamed events).
/// A missing/null/malformed/negative value stays `None` so unknown pricing is never fabricated
/// as zero, while an explicit numeric zero remains a known zero.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub(crate) fn cost_micros_to_micros(value: &Value) -> Option<u64> {
    if let Some(integer) = value.as_u64() {
        return Some(integer);
    }
    let number = value.as_f64()?;
    if !number.is_finite() || number < 0.0 {
        return None;
    }
    let micros = number.round();
    if !(0.0..=9_007_199_254_740_991.0).contains(&micros) {
        return None;
    }
    Some(micros as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opencode::redact::Redactor;

    fn redactor() -> Redactor {
        Redactor::new(&["TEST_KnownSecret".to_owned()])
    }

    #[test]
    fn maps_text_tool_usage_and_ignores_other_sessions() {
        let redactor = redactor();
        let text = r#"{"type":"message.part.updated","properties":{"part":{"id":"p1","sessionID":"ses_1","messageID":"m1","type":"text","text":"password=TEST_Secret atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz TEST_KnownSecret"}}}"#;
        let mapped = map_event(None, text, Some("ses_1"), &redactor, 2048).expect("mapped");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Text);
        assert_eq!(mapped.event.session_id.as_deref(), Some("ses_1"));
        let rendered = mapped.event.text.expect("text");
        assert!(!rendered.contains("TEST_Secret"));
        assert!(!rendered.contains("atr_pat_TEST_"));
        assert!(!rendered.contains("TEST_KnownSecret"));
        assert!(rendered.contains("[REDACTED]"));

        let other = r#"{"type":"message.part.updated","properties":{"part":{"sessionID":"ses_2","type":"text","text":"secret of other session"}}}"#;
        assert!(map_event(None, other, Some("ses_1"), &redactor, 2048).is_none());

        let tool = r#"{"type":"message.part.updated","properties":{"part":{"sessionID":"ses_1","type":"tool","tool":"bash","state":{"status":"completed","output":"ok"}}}}"#;
        let mapped = map_event(None, tool, Some("ses_1"), &redactor, 2048).expect("tool");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Tool);
        assert_eq!(mapped.event.tool_name.as_deref(), Some("bash"));
        assert_eq!(mapped.event.tool_status.as_deref(), Some("completed"));

        let usage = r#"{"type":"message.updated","properties":{"sessionID":"ses_1","info":{"id":"m1","tokens":{"input":10,"output":5},"cost":0.25}}}"#;
        let mapped = map_event(None, usage, Some("ses_1"), &redactor, 2048).expect("usage");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.message_id.as_deref(), Some("m1"));
        assert_eq!(mapped.event.input_tokens, Some(10));
        assert_eq!(mapped.event.output_tokens, Some(5));
        assert_eq!(mapped.event.cost_micros, Some(250_000));

        let step_finish = r#"{"type":"message.part.updated","properties":{"part":{"id":"p2","sessionID":"ses_1","messageID":"m2","type":"step-finish","tokens":{"input":7,"output":3},"cost":0}}}"#;
        let mapped = map_event(None, step_finish, Some("ses_1"), &redactor, 2048)
            .expect("step-finish usage");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(
            mapped.event.message_id.as_deref(),
            Some("m2"),
            "step-finish events must keep their message identity for per-step accounting"
        );
        assert_eq!(
            mapped.event.part_id.as_deref(),
            Some("p2"),
            "step-finish events must keep their part identity for replay deduplication"
        );
        assert_eq!(mapped.event.input_tokens, Some(7));
        assert_eq!(mapped.event.output_tokens, Some(3));
        assert_eq!(
            mapped.event.cost_micros,
            Some(0),
            "explicit zero cost stays zero"
        );
    }

    #[test]
    fn maps_explicit_micro_unit_cost_fields_in_streamed_usage_events() {
        let redactor = redactor();
        for (label, payload, expected_cost) in [
            (
                "message.updated",
                r#"{"type":"message.updated","properties":{"sessionID":"ses_1","info":{"id":"m_micros","tokens":{"input":140,"output":20},"cost_micros":30}}}"#,
                Some(30),
            ),
            (
                "step-finish",
                r#"{"type":"message.part.updated","properties":{"part":{"id":"p_micros","sessionID":"ses_1","messageID":"m_micros","type":"step-finish","tokens":{"input":140,"output":20},"cost_micros":30}}}"#,
                Some(30),
            ),
            (
                "session.step.ended",
                r#"{"type":"session.step.ended","data":{"sessionID":"ses_1","assistantMessageID":"m_micros","tokens":{"input":140,"output":20},"cost_micros":30}}"#,
                Some(30),
            ),
            (
                "session.usage.updated zero",
                r#"{"type":"session.usage.updated","data":{"sessionID":"ses_1","tokens":{"input":0,"output":0},"cost_micros":0}}"#,
                Some(0),
            ),
            (
                "malformed cost_micros stays unknown",
                r#"{"type":"message.updated","properties":{"sessionID":"ses_1","info":{"id":"m_bad","tokens":{"input":10,"output":5},"cost_micros":"30"}}}"#,
                None,
            ),
        ] {
            let mapped = map_event(None, payload, Some("ses_1"), &redactor, 2048)
                .unwrap_or_else(|| panic!("{label}: expected mapped usage event"));
            assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage, "{label}");
            assert_eq!(mapped.event.cost_micros, expected_cost, "{label}");
        }
    }

    #[test]
    fn maps_unreported_completed_steps_as_usage_observations_without_counters() {
        let redactor = redactor();
        let step_finish = r#"{"type":"message.part.updated","properties":{"part":{"id":"p3","sessionID":"ses_1","messageID":"m3","type":"step-finish"}}}"#;
        let mapped = map_event(None, step_finish, Some("ses_1"), &redactor, 2048)
            .expect("unreported step-finish");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.message_id.as_deref(), Some("m3"));
        assert_eq!(mapped.event.input_tokens, None);
        assert_eq!(mapped.event.output_tokens, None);
        assert_eq!(mapped.event.cost_micros, None);

        let step_ended = r#"{"type":"session.step.ended","data":{"sessionID":"ses_1","assistantMessageID":"msg_3"}}"#;
        let mapped = map_event(None, step_ended, Some("ses_1"), &redactor, 2048)
            .expect("unreported session.step.ended");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.message_id.as_deref(), Some("msg_3"));
        assert_eq!(mapped.event.input_tokens, None);
        assert_eq!(mapped.event.output_tokens, None);
        assert_eq!(mapped.event.cost_micros, None);
    }

    #[test]
    fn maps_completed_steps_without_identity_as_usage_observations() {
        let redactor = redactor();
        let step_finish = r#"{"type":"message.part.updated","properties":{"part":{"id":"p4","sessionID":"ses_1","type":"step-finish","tokens":{"input":100,"output":20},"cost":0.00003}}}"#;
        let mapped = map_event(None, step_finish, Some("ses_1"), &redactor, 2048)
            .expect("unidentified step-finish");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.message_id, None);
        assert_eq!(
            mapped.event.part_id.as_deref(),
            Some("p4"),
            "unidentified completed parts must keep their part id"
        );
        assert_eq!(mapped.event.input_tokens, Some(100));
        assert_eq!(mapped.event.output_tokens, Some(20));
        assert_eq!(mapped.event.cost_micros, Some(30));

        let step_ended = r#"{"type":"session.step.ended","data":{"sessionID":"ses_1"}}"#;
        let mapped = map_event(None, step_ended, Some("ses_1"), &redactor, 2048)
            .expect("unidentified unreported session.step.ended");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.message_id, None);
        assert_eq!(mapped.event.input_tokens, None);
        assert_eq!(mapped.event.output_tokens, None);
        assert_eq!(mapped.event.cost_micros, None);

        // Root event id is retained on completed steps that omit message and part ids so
        // replayed deliveries can be deduplicated while distinct events still sum.
        let root_step = r#"{"id":"evt_root_1","type":"message.part.updated","properties":{"part":{"sessionID":"ses_1","type":"step-finish","tokens":{"input":70,"output":10},"cost_micros":15}}}"#;
        let mapped = map_event(None, root_step, Some("ses_1"), &redactor, 2048)
            .expect("root-event identified step-finish");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.message_id, None);
        assert_eq!(mapped.event.part_id, None);
        assert_eq!(mapped.event.event_id.as_deref(), Some("evt_root_1"));
        assert_eq!(mapped.event.input_tokens, Some(70));
        assert_eq!(mapped.event.output_tokens, Some(10));
        assert_eq!(mapped.event.cost_micros, Some(15));

        let root_step_ended = r#"{"id":"evt_root_2","type":"session.step.ended","data":{"sessionID":"ses_1","tokens":{"input":40},"cost_micros":30}}"#;
        let mapped = map_event(None, root_step_ended, Some("ses_1"), &redactor, 2048)
            .expect("root-event identified session.step.ended");
        assert_eq!(mapped.event.event_id.as_deref(), Some("evt_root_2"));
        assert_eq!(mapped.event.input_tokens, Some(40));
        assert_eq!(mapped.event.output_tokens, None);
        assert_eq!(mapped.event.cost_micros, Some(30));

        // The JSON event id stays authoritative when the same event is replayed under a
        // different explicit SSE transport id, so replays deduplicate instead of double counting.
        let mapped = map_event_with_transport_id(
            None,
            r#"{"id":"evt_root_1","type":"message.part.updated","properties":{"part":{"sessionID":"ses_1","type":"step-finish","tokens":{"input":70,"output":10},"cost_micros":15}}}"#,
            Some("transport_replay_b"),
            Some("ses_1"),
            &redactor,
            2048,
        )
        .expect("replayed root-event under a distinct transport id");
        assert_eq!(mapped.event.event_id.as_deref(), Some("evt_root_1"));
        let mut replay_usage = crate::opencode::runtime::StreamUsage::default();
        let first = map_event(None, root_step, Some("ses_1"), &redactor, 2048)
            .expect("first root-event delivery");
        replay_usage.observe(&first.event);
        replay_usage.observe(&mapped.event);
        assert_eq!(replay_usage.input_tokens, Some(70));
        assert_eq!(replay_usage.output_tokens, Some(10));
        assert_eq!(replay_usage.cost_micros, Some(15));

        // Explicit transport id identifies an event when the JSON envelope has no root id.
        let mapped = map_event_with_transport_id(
            None,
            r#"{"type":"session.step.ended","data":{"sessionID":"ses_1","tokens":{"input":55},"cost_micros":25}}"#,
            Some("transport_evt_9"),
            Some("ses_1"),
            &redactor,
            2048,
        )
        .expect("transport-identified step");
        assert_eq!(mapped.event.event_id.as_deref(), Some("transport_evt_9"));
        assert_eq!(mapped.event.input_tokens, Some(55));
        assert_eq!(mapped.event.cost_micros, Some(25));

        // Root/session-level events can carry nested part/message identity objects.
        let mapped = map_event(
            None,
            r#"{"type":"session.step.ended","data":{"sessionID":"ses_1","part":{"id":"prt_root_nested","messageID":"msg_root_nested"},"tokens":{"input":60,"output":8},"cost_micros":12}}"#,
            Some("ses_1"),
            &redactor,
            2048,
        )
        .expect("nested root-session step");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.part_id.as_deref(), Some("prt_root_nested"));
        assert_eq!(mapped.event.message_id.as_deref(), Some("msg_root_nested"));
        assert_eq!(mapped.event.input_tokens, Some(60));
        assert_eq!(mapped.event.output_tokens, Some(8));
        assert_eq!(mapped.event.cost_micros, Some(12));

        let mapped = map_event(
            None,
            r#"{"type":"session.step.ended","properties":{"sessionID":"ses_1","message":{"id":"msg_root_only"},"tokens":{"input":9},"cost_micros":4}}"#,
            Some("ses_1"),
            &redactor,
            2048,
        )
        .expect("nested root-session message");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.part_id, None);
        assert_eq!(mapped.event.message_id.as_deref(), Some("msg_root_only"));
        assert_eq!(mapped.event.input_tokens, Some(9));
        assert_eq!(mapped.event.cost_micros, Some(4));
    }

    #[test]
    fn maps_nested_root_session_part_with_split_counters() {
        let redactor = redactor();
        // Nested root-session part identity can also carry counters split between the nested
        // `part` object (input) and the outer `data` object (output and cost).
        let mapped = map_event(
            None,
            r#"{"type":"session.step.ended","data":{"sessionID":"ses_1","part":{"id":"prt_root_split","messageID":"msg_root_split","tokens":{"input":140}},"tokens":{"output":20},"cost_micros":30}}"#,
            Some("ses_1"),
            &redactor,
            2048,
        )
        .expect("nested root-session split step");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.part_id.as_deref(), Some("prt_root_split"));
        assert_eq!(mapped.event.message_id.as_deref(), Some("msg_root_split"));
        assert_eq!(mapped.event.input_tokens, Some(140));
        assert_eq!(mapped.event.output_tokens, Some(20));
        assert_eq!(mapped.event.cost_micros, Some(30));
    }

    #[test]
    fn maps_nested_usage_object_and_stripped_message_update_alias() {
        let redactor = redactor();
        // Root-session stream envelope may nest counters under `usage` just like final stats.
        let mapped = map_event(
            None,
            r#"{"type":"session.step.ended","data":{"sessionID":"ses_1","part":{"id":"prt_usage_nested","messageID":"msg_usage_nested"},"usage":{"tokens":{"input":140,"output":20},"cost_micros":30}}}"#,
            Some("ses_1"),
            &redactor,
            2048,
        )
        .expect("nested usage object");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.part_id.as_deref(), Some("prt_usage_nested"));
        assert_eq!(mapped.event.input_tokens, Some(140));
        assert_eq!(mapped.event.output_tokens, Some(20));
        assert_eq!(mapped.event.cost_micros, Some(30));

        // A legacy `message.updated` replay with its `info.id` removed keeps usage counters but
        // no message identity; its JSON event id is how the worker links it to the identity
        // delivery.
        let mapped = map_event(
            None,
            r#"{"id":"evt_legacy_alias","type":"message.updated","properties":{"sessionID":"ses_1","info":{"cost_micros":15}}}"#,
            Some("ses_1"),
            &redactor,
            2048,
        )
        .expect("stripped legacy message update");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.event_type, "message.updated");
        assert_eq!(mapped.event.event_id.as_deref(), Some("evt_legacy_alias"));
        assert_eq!(mapped.event.message_id, None);
        assert_eq!(mapped.event.cost_micros, Some(15));
        assert_eq!(mapped.event.input_tokens, None);
    }

    #[test]
    fn merges_usage_counters_split_across_properties_info_and_part() {
        let redactor = redactor();
        // Input tokens live on `properties`, output tokens and cost on nested `info`.
        let split_properties_info = r#"{"type":"message.updated","properties":{"sessionID":"ses_1","tokens":{"input":140},"info":{"id":"m_split","tokens":{"output":20},"cost_micros":30}}}"#;
        let mapped = map_event(None, split_properties_info, Some("ses_1"), &redactor, 2048)
            .expect("split properties/info message update");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.message_id.as_deref(), Some("m_split"));
        assert_eq!(mapped.event.input_tokens, Some(140));
        assert_eq!(mapped.event.output_tokens, Some(20));
        assert_eq!(mapped.event.cost_micros, Some(30));

        // Reverse split: cost on `properties`, both token counters on nested `info`.
        let split_info_properties = r#"{"type":"message.updated","properties":{"sessionID":"ses_1","cost":0.00003,"info":{"id":"m_reverse","tokens":{"input":140,"output":20}}}}"#;
        let mapped = map_event(None, split_info_properties, Some("ses_1"), &redactor, 2048)
            .expect("split info/properties message update");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.input_tokens, Some(140));
        assert_eq!(mapped.event.output_tokens, Some(20));
        assert_eq!(mapped.event.cost_micros, Some(30));

        // Completed-step part: input on part, output/cost on the outer `properties` object.
        let split_part_properties = r#"{"type":"message.part.updated","properties":{"sessionID":"ses_1","tokens":{"output":20},"cost_micros":30,"part":{"id":"prt_split","messageID":"m_part","sessionID":"ses_1","type":"step-finish","tokens":{"input":140}}}}"#;
        let mapped = map_event(None, split_part_properties, Some("ses_1"), &redactor, 2048)
            .expect("split part/properties step-finish");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.part_id.as_deref(), Some("prt_split"));
        assert_eq!(mapped.event.message_id.as_deref(), Some("m_part"));
        assert_eq!(mapped.event.input_tokens, Some(140));
        assert_eq!(mapped.event.output_tokens, Some(20));
        assert_eq!(mapped.event.cost_micros, Some(30));
    }

    #[test]
    fn maps_v2_text_tool_usage_and_execution_events() {
        let redactor = redactor();
        let text = r#"{"id":"evt_1","type":"session.text.delta","data":{"sessionID":"ses_1","assistantMessageID":"msg_1","ordinal":0,"delta":"hello TEST_KnownSecret"}}"#;
        let mapped = map_event(None, text, Some("ses_1"), &redactor, 2048).expect("text");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Text);
        assert_eq!(mapped.event.message_id.as_deref(), Some("msg_1"));
        assert!(mapped.event.text.expect("text").contains("hello"));
        assert!(mapped.terminal.is_none());

        let reasoning = r#"{"type":"session.reasoning.delta","data":{"sessionID":"ses_1","assistantMessageID":"msg_1","delta":"thinking"}}"#;
        let mapped = map_event(None, reasoning, Some("ses_1"), &redactor, 2048).expect("reasoning");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Reasoning);
        assert_eq!(mapped.event.text.as_deref(), Some("thinking"));

        let tool = r#"{"type":"session.tool.success","data":{"sessionID":"ses_1","assistantMessageID":"msg_1","tool":"bash","output":"ok"}}"#;
        let mapped = map_event(None, tool, Some("ses_1"), &redactor, 2048).expect("tool");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Tool);
        assert_eq!(mapped.event.tool_name.as_deref(), Some("bash"));
        assert_eq!(mapped.event.tool_status.as_deref(), Some("completed"));
        assert_eq!(mapped.event.text.as_deref(), Some("ok"));

        let usage = r#"{"type":"session.usage.updated","data":{"sessionID":"ses_1","cost":0,"tokens":{"input":253,"output":12,"reasoning":17,"cache":{"read":3584,"write":0}}}}"#;
        let mapped = map_event(None, usage, Some("ses_1"), &redactor, 2048).expect("usage");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.input_tokens, Some(253));
        assert_eq!(mapped.event.output_tokens, Some(12));
        assert_eq!(
            mapped.event.message_id, None,
            "session usage snapshots without a message id stay session-scoped"
        );

        let step = r#"{"type":"session.step.ended","data":{"sessionID":"ses_1","assistantMessageID":"msg_2","cost":0.5,"tokens":{"input":11,"output":4}}}"#;
        let mapped = map_event(None, step, Some("ses_1"), &redactor, 2048).expect("v2 step usage");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Usage);
        assert_eq!(mapped.event.message_id.as_deref(), Some("msg_2"));
        assert_eq!(mapped.event.input_tokens, Some(11));
        assert_eq!(mapped.event.output_tokens, Some(4));
        assert_eq!(mapped.event.cost_micros, Some(500_000));

        let succeeded = r#"{"type":"session.execution.succeeded","data":{"sessionID":"ses_1"}}"#;
        let mapped = map_event(None, succeeded, Some("ses_1"), &redactor, 2048)
            .expect("execution succeeded");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Idle);
        assert_eq!(mapped.terminal, Some(TerminalSignal::Idle));

        let failed = r#"{"type":"session.execution.failed","data":{"sessionID":"ses_1","error":{"type":"ProviderError","message":"bad TEST_KnownSecret"}}}"#;
        let mapped = map_event(None, failed, Some("ses_1"), &redactor, 2048).expect("failed");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Error);
        assert!(matches!(
            mapped.terminal,
            Some(TerminalSignal::Error { .. })
        ));
        assert!(
            !serde_json::to_string(&mapped.event)
                .expect("json")
                .contains("TEST_KnownSecret")
        );

        let other = r#"{"type":"session.execution.succeeded","data":{"sessionID":"ses_2"}}"#;
        assert!(map_event(None, other, Some("ses_1"), &redactor, 2048).is_none());
    }

    #[test]
    fn maps_error_and_tolerates_malformed_or_unknown_payloads() {
        let redactor = redactor();
        let error = r#"{"type":"session.error","properties":{"sessionID":"ses_1","error":{"type":"ProviderError","message":"bad TEST_KnownSecret"}}}"#;
        let mapped = map_event(None, error, Some("ses_1"), &redactor, 2048).expect("error");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Error);
        assert_eq!(mapped.event.error_code.as_deref(), Some("ProviderError"));
        assert!(matches!(
            mapped.terminal,
            Some(TerminalSignal::Error { .. })
        ));
        let rendered = serde_json::to_string(&mapped.event).expect("json");
        assert!(!rendered.contains("TEST_KnownSecret"));

        assert!(map_event(None, "{not json", Some("ses_1"), &redactor, 2048).is_none());
        assert!(map_event(None, "[]", Some("ses_1"), &redactor, 2048).is_none());
        let unknown = r#"{"type":"custom.unknown","properties":{"sessionID":"ses_1"}}"#;
        let mapped = map_event(None, unknown, Some("ses_1"), &redactor, 2048).expect("unknown");
        assert_eq!(mapped.event.kind, OpenCodeEventKind::Unknown);
        assert!(mapped.terminal.is_none());

        let long = format!(
            r#"{{"type":"message.part.delta","properties":{{"sessionID":"ses_1","field":"text","delta":"{}"}}}}"#,
            "ž".repeat(100)
        );
        let mapped = map_event(None, &long, Some("ses_1"), &redactor, 32).expect("capped");
        assert!(mapped.event.truncated);
        assert!(mapped.event.text.expect("text").len() <= 32);
    }
}

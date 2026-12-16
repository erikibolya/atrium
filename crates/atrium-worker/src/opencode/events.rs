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
    /// Message id when present.
    pub message_id: Option<String>,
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
#[allow(clippy::too_many_lines)]
pub(crate) fn map_event(
    sse_event_type: Option<&str>,
    data: &str,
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
        message_id: None,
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
            if let Some((input, output, cost)) =
                read_usage(properties).or_else(|| properties_object.and_then(read_usage_map))
            {
                event.kind = OpenCodeEventKind::Usage;
                event.input_tokens = input;
                event.output_tokens = output;
                event.cost_micros = cost;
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
                        if let Some((input, output, cost)) = read_usage_map(part) {
                            event.kind = OpenCodeEventKind::Usage;
                            event.input_tokens = input;
                            event.output_tokens = output;
                            event.cost_micros = cost;
                        } else {
                            event.kind = OpenCodeEventKind::Unknown;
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
            if let Some((input, output, cost)) = read_usage(properties).or_else(|| read_usage(info))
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
            if let Some((input, output, cost)) = read_usage(properties).or_else(|| read_usage(info))
            {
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

    event.truncated = truncated;
    Some(MappedEvent { event, terminal })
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

fn read_usage(value: &Value) -> Option<(Option<u64>, Option<u64>, Option<u64>)> {
    read_usage_map(value.as_object()?)
}

fn read_usage_map(
    object: &serde_json::Map<String, Value>,
) -> Option<(Option<u64>, Option<u64>, Option<u64>)> {
    let cost = object.get("cost").and_then(cost_to_micros);
    let tokens = object.get("tokens").and_then(Value::as_object);
    let input = tokens
        .and_then(|tokens| tokens.get("input").and_then(Value::as_u64))
        .or_else(|| object.get("input_tokens").and_then(Value::as_u64));
    let output = tokens
        .and_then(|tokens| tokens.get("output").and_then(Value::as_u64))
        .or_else(|| object.get("output_tokens").and_then(Value::as_u64));
    if cost.is_none() && input.is_none() && output.is_none() {
        return None;
    }
    Some((input, output, cost))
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
        assert_eq!(mapped.event.input_tokens, Some(10));
        assert_eq!(mapped.event.output_tokens, Some(5));
        assert_eq!(mapped.event.cost_micros, Some(250_000));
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

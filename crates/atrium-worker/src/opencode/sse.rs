//! Incremental, bounded Server-Sent Events parser.
//!
//! Parses arbitrary byte chunks (including chunks split inside UTF-8 sequences or lines), tolerates
//! non-UTF-8 bytes via lossy decoding, ignores comments/unknown fields/missing colons per the SSE
//! specification, joins multi-line `data:` fields and caps event payload memory. An event whose
//! data exceeds the configured byte cap is discarded with [`SseItem::Skipped`] rather than buffered.

/// Maximum bytes buffered for one SSE line beyond the event cap (defensive line bound).
const LINE_OVERHEAD_BYTES: usize = 1024;

/// One parsed SSE event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    /// SSE `event:` field (defaults to `message` when absent, matching `EventSource`).
    pub event: String,
    /// Joined `data:` payload.
    pub data: String,
    /// Last seen `id:` field, if any (per SSE semantics this remains set for subsequent events
    /// that omit their own `id:` line).
    pub id: Option<String>,
    /// True when this event carried its own explicit `id:` field rather than inheriting the
    /// previous event's last id.
    pub id_explicit: bool,
    /// Optional `retry:` field in milliseconds.
    pub retry: Option<u64>,
    /// True when the event type was explicitly supplied by the SSE `event:` field.
    pub explicit_event: bool,
}

/// Parser output item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SseItem {
    /// Complete event with bounded data.
    Event(SseEvent),
    /// Event discarded because its data exceeded the parser cap.
    Skipped {
        /// Reason label (`oversized`).
        reason: &'static str,
    },
}

/// Incremental SSE parser with a strict per-event data cap.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub struct SseParser {
    max_event_bytes: usize,
    line: Vec<u8>,
    discard_line: bool,
    data: String,
    event: Option<String>,
    last_id: Option<String>,
    current_id_explicit: bool,
    retry: Option<u64>,
    has_data: bool,
    oversized: bool,
}

impl SseParser {
    /// Creates a parser with a maximum buffered data size per event.
    #[must_use]
    pub fn new(max_event_bytes: usize) -> Self {
        Self {
            max_event_bytes: max_event_bytes.max(1),
            line: Vec::new(),
            discard_line: false,
            data: String::new(),
            event: None,
            last_id: None,
            current_id_explicit: false,
            retry: None,
            has_data: false,
            oversized: false,
        }
    }

    /// Feeds a byte chunk and returns every event completed by the chunk.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<SseItem> {
        let mut out = Vec::new();
        for &byte in bytes {
            if byte == b'\n' {
                let mut line = std::mem::take(&mut self.line);
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                if self.discard_line {
                    self.discard_line = false;
                } else {
                    self.process_line(&line, &mut out);
                }
            } else if self.discard_line {
                // Discard oversized line bytes until its terminating newline.
            } else if self.line.len() < self.max_event_bytes.saturating_add(LINE_OVERHEAD_BYTES) {
                self.line.push(byte);
            } else {
                self.line.clear();
                self.discard_line = true;
                self.reset_event();
                self.oversized = true;
            }
        }
        out
    }

    /// Discards any unterminated event per the SSE specification.
    pub fn finish(&mut self) {
        self.line.clear();
        self.discard_line = false;
        self.reset_event();
    }

    fn process_line(&mut self, line: &[u8], out: &mut Vec<SseItem>) {
        if line.is_empty() {
            self.dispatch(out);
            return;
        }
        let text = String::from_utf8_lossy(line);
        if text.starts_with(':') {
            return;
        }
        let (field, value) = match text.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (text.as_ref(), ""),
        };
        match field {
            "event" => {
                self.event = if value.is_empty() {
                    None
                } else {
                    Some(cap_text(value, 256))
                };
            }
            "data" => {
                if self.oversized {
                    return;
                }
                let extra = value.len() + usize::from(self.has_data);
                if self.data.len().saturating_add(extra) > self.max_event_bytes {
                    self.data.clear();
                    self.oversized = true;
                    self.has_data = false;
                    return;
                }
                if self.has_data {
                    self.data.push('\n');
                }
                self.data.push_str(value);
                self.has_data = true;
            }
            "id" => {
                if !value.contains('\0') {
                    self.last_id = Some(cap_text(value, 256));
                    self.current_id_explicit = true;
                }
            }
            "retry" => {
                if let Ok(ms) = value.parse::<u64>() {
                    self.retry = Some(ms);
                }
            }
            _ => {}
        }
    }

    fn dispatch(&mut self, out: &mut Vec<SseItem>) {
        let id_explicit = self.current_id_explicit;
        self.current_id_explicit = false;
        if self.oversized {
            out.push(SseItem::Skipped {
                reason: "oversized",
            });
            self.reset_event();
            self.line.clear();
            return;
        }
        if !self.has_data {
            self.event = None;
            return;
        }
        let explicit = self.event.is_some();
        out.push(SseItem::Event(SseEvent {
            event: self.event.take().unwrap_or_else(|| "message".to_owned()),
            data: std::mem::take(&mut self.data),
            id: self.last_id.clone(),
            id_explicit,
            retry: self.retry,
            explicit_event: explicit,
        }));
        self.has_data = false;
        self.retry = None;
    }

    fn reset_event(&mut self) {
        self.data.clear();
        self.event = None;
        self.has_data = false;
        self.oversized = false;
    }
}

fn cap_text(value: &str, max_bytes: usize) -> String {
    crate::opencode::redact::cap_utf8(value, max_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chunked_multiline_comment_and_crlf_events() {
        let mut parser = SseParser::new(1024);
        let mut items = parser.push(b": keepalive\r\n\r\ndata: line1\r\ndata: line2\r\n\r\n");
        items.extend(parser.push(b"event: custom\nid: 7\nretry: 1500\ndata: {}\r\n\r\n"));
        assert_eq!(items.len(), 2);
        let SseItem::Event(first) = &items[0] else {
            panic!("expected event");
        };
        assert_eq!(first.event, "message");
        assert_eq!(first.data, "line1\nline2");
        assert!(!first.explicit_event);
        let SseItem::Event(second) = &items[1] else {
            panic!("expected event");
        };
        assert_eq!(second.event, "custom");
        assert!(second.explicit_event);
        assert_eq!(second.data, "{}");
        assert_eq!(second.id.as_deref(), Some("7"));
        assert!(second.id_explicit);
        assert_eq!(second.retry, Some(1500));

        // A subsequent event without its own `id:` inherits the last SSE id for Last-Event-ID
        // purposes, but must be marked as not explicitly carrying that id.
        items.extend(parser.push(b"data: {\"continue\":true}\n\n"));
        let SseItem::Event(third) = &items[2] else {
            panic!("expected inherited-id event");
        };
        assert_eq!(third.id.as_deref(), Some("7"));
        assert!(!third.id_explicit);
    }

    #[test]
    fn tolerates_split_lines_non_utf8_unknown_fields_and_oversized_events() {
        let mut parser = SseParser::new(128);
        let payload = b"data: {\"a\":\"bad\xff\xfe\"}\n\n";
        let mut items = Vec::new();
        for chunk in payload.chunks(3) {
            items.extend(parser.push(chunk));
        }
        assert_eq!(items.len(), 1);
        let SseItem::Event(event) = &items[0] else {
            panic!("expected event");
        };
        assert!(event.data.contains('\u{FFFD}'));
        assert!(event.data.starts_with("{\"a\":"));

        let oversized = format!("data: {}\n\n", "x".repeat(256));
        let mut items = parser.push(oversized.as_bytes());
        items.extend(parser.push(b"data: ok\n\n"));
        assert!(matches!(
            items[0],
            SseItem::Skipped {
                reason: "oversized"
            }
        ));
        let SseItem::Event(after) = &items[1] else {
            panic!("expected recovered event");
        };
        assert_eq!(after.data, "ok");

        let mut items = parser.push(b"unknown: field\n:comment\n\n");
        assert_eq!(items, Vec::<SseItem>::new());
        items.extend(parser.push(b"data: unterminated"));
        parser.finish();
        assert_eq!(items, Vec::<SseItem>::new());
        items.extend(parser.push(b"data: fresh\n\n"));
        assert_eq!(items.len(), 1);
    }
}

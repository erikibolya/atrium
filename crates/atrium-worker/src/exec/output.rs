//! Bounded, redacted stdout/stderr capture and bounded streaming chunks.
//!
//! Captured output is bounded per stream and by a combined total budget. Truncation keeps the
//! head of the stream, applies UTF-8-safe lossy decoding for non-UTF-8 bytes, and appends the
//! deterministic [`TRUNCATION_MARKER`] when it fits within the cap. The final captured text
//! (including any marker) never exceeds the configured byte cap.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use atrium_core::redaction::RedactionConfig;

/// Default per-stream captured output cap (1 MiB).
pub const DEFAULT_STREAM_BYTES: usize = 1024 * 1024;
/// Default maximum bytes sent to the streaming callback per chunk.
pub const DEFAULT_STREAM_CHUNK_BYTES: usize = 4096;
/// Deterministic marker appended when captured output is truncated.
pub const TRUNCATION_MARKER: &str = "\n[truncated]";

/// Extra raw bytes retained beyond the capture cap so known secrets/patterns crossing the cap
/// boundary are fully redacted before the final UTF-8-safe truncation.
const REDACTION_RETENTION_MARGIN_BYTES: usize = 1024;

/// Which captured stream a chunk or count belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputStream {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

impl OutputStream {
    /// Stable lowercase stream name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stdout => "stdout",
            Self::Stderr => "stderr",
        }
    }
}

impl fmt::Display for OutputStream {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Per-stream and combined byte caps plus the streaming chunk bound.
///
/// The combined `total_bytes` budget is allocated deterministically: stdout first (up to its cap
/// or the total), then stderr from the remainder. With the defaults both streams get 1 MiB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputCaps {
    /// Maximum captured bytes for stdout (including any truncation marker).
    pub stdout_bytes: usize,
    /// Maximum captured bytes for stderr (including any truncation marker).
    pub stderr_bytes: usize,
    /// Maximum combined captured bytes across stdout and stderr.
    pub total_bytes: usize,
    /// Maximum bytes per streaming callback chunk.
    pub stream_chunk_bytes: usize,
}

impl Default for OutputCaps {
    fn default() -> Self {
        Self::new(DEFAULT_STREAM_BYTES, DEFAULT_STREAM_BYTES)
    }
}

impl OutputCaps {
    /// Creates caps with per-stream limits and a combined limit equal to their sum.
    #[must_use]
    pub fn new(stdout_bytes: usize, stderr_bytes: usize) -> Self {
        Self {
            stdout_bytes,
            stderr_bytes,
            total_bytes: stdout_bytes.saturating_add(stderr_bytes),
            stream_chunk_bytes: DEFAULT_STREAM_CHUNK_BYTES,
        }
    }

    /// Creates caps with the same byte limit for both streams.
    #[must_use]
    pub fn per_stream(bytes: usize) -> Self {
        Self::new(bytes, bytes)
    }

    /// Overrides the combined total byte budget.
    #[must_use]
    pub const fn with_total_bytes(mut self, total_bytes: usize) -> Self {
        self.total_bytes = total_bytes;
        self
    }

    /// Overrides the maximum streaming callback chunk size.
    #[must_use]
    pub const fn with_stream_chunk_bytes(mut self, stream_chunk_bytes: usize) -> Self {
        self.stream_chunk_bytes = stream_chunk_bytes;
        self
    }

    /// Returns the effective `(stdout, stderr)` budgets after applying the combined cap.
    #[must_use]
    pub fn effective_budgets(&self) -> (usize, usize) {
        let stdout = self.stdout_bytes.min(self.total_bytes);
        let stderr = self
            .stderr_bytes
            .min(self.total_bytes.saturating_sub(stdout));
        (stdout, stderr)
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.stream_chunk_bytes == 0 {
            return Err("stream_chunk_bytes must be greater than zero");
        }
        Ok(())
    }
}

/// Captured text for one stream with raw byte counts and truncation metadata.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BoundedOutput {
    /// Redacted, UTF-8-safe captured text. Never exceeds the effective stream cap in bytes.
    pub text: String,
    /// Total raw bytes produced by the process on this stream.
    pub bytes_total: u64,
    /// Byte length of `text` (including any truncation marker).
    pub bytes_captured: usize,
    /// True when any output was dropped or shortened to respect the stream cap.
    pub truncated: bool,
}

/// A bounded, redacted chunk delivered to the streaming callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamChunk {
    /// Stream the chunk came from.
    pub stream: OutputStream,
    /// Redacted UTF-8 text; byte length never exceeds the configured chunk or stream cap.
    pub text: String,
}

/// Callback invoked with bounded, redacted output chunks.
pub type StreamCallback = Arc<dyn Fn(StreamChunk) + Send + Sync + 'static>;

/// Custom redaction hook applied after built-in pattern/known-secret redaction.
///
/// The runner's built-in redaction uses `atrium-core` patterns and configured known secrets. A
/// hook can strip additional application-specific sentinels. Streaming applies the hook to
/// complete buffered lines/PEM blocks; captured output applies it to the full captured text.
pub trait OutputRedactor: Send + Sync {
    /// Redacts text and returns the safe replacement.
    fn redact(&self, text: &str) -> String;
}

/// Floors `index` to a UTF-8 character boundary in `text`.
pub(crate) fn floor_char_boundary(text: &str, index: usize) -> usize {
    let mut bounded = index.min(text.len());
    while bounded > 0 && !text.is_char_boundary(bounded) {
        bounded -= 1;
    }
    bounded
}

fn truncate_with_marker(text: &str, cap: usize) -> String {
    if cap == 0 {
        return String::new();
    }
    let marker = TRUNCATION_MARKER;
    if cap < marker.len() {
        let end = floor_char_boundary(text, cap.min(text.len()));
        return text[..end].to_owned();
    }
    let content_budget = cap - marker.len();
    let end = floor_char_boundary(text, content_budget.min(text.len()));
    let mut output = String::with_capacity(end + marker.len());
    output.push_str(&text[..end]);
    output.push_str(marker);
    output
}

/// Incremental UTF-8 lossy decoder that does not corrupt multi-byte characters split across reads.
#[derive(Debug, Default)]
pub(crate) struct LossyUtf8Decoder {
    pending: Vec<u8>,
}

impl LossyUtf8Decoder {
    pub(crate) fn push(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let mut output = String::new();
        let mut index = 0usize;
        while index < self.pending.len() {
            match std::str::from_utf8(&self.pending[index..]) {
                Ok(valid) => {
                    output.push_str(valid);
                    index = self.pending.len();
                }
                Err(error) => {
                    let valid_up_to = error.valid_up_to();
                    if valid_up_to > 0 {
                        if let Ok(prefix) =
                            std::str::from_utf8(&self.pending[index..index + valid_up_to])
                        {
                            output.push_str(prefix);
                        }
                        index += valid_up_to;
                    }
                    match error.error_len() {
                        Some(length) => {
                            output.push('\u{FFFD}');
                            index += length;
                        }
                        None => break,
                    }
                }
            }
        }
        let tail = self.pending.split_off(index.min(self.pending.len()));
        self.pending = tail;
        output
    }

    pub(crate) fn finish(&mut self) -> String {
        if self.pending.is_empty() {
            String::new()
        } else {
            self.pending.clear();
            "\u{FFFD}".to_owned()
        }
    }
}

/// Built-in redaction pipeline: core pattern/known-secret redaction plus an optional hook.
#[derive(Clone)]
pub(crate) struct RedactionPipeline {
    config: RedactionConfig,
    hook: Option<Arc<dyn OutputRedactor>>,
    retention_margin_bytes: usize,
}

impl RedactionPipeline {
    pub(crate) fn new(known_secrets: &[String], hook: Option<Arc<dyn OutputRedactor>>) -> Self {
        let mut config = RedactionConfig::new().without_control_char_scrubbing();
        let mut longest_secret = 0usize;
        for secret in known_secrets {
            longest_secret = longest_secret.max(secret.len());
            config = config.with_known_secret(secret.clone());
        }
        Self {
            config,
            hook,
            retention_margin_bytes: REDACTION_RETENTION_MARGIN_BYTES.saturating_add(longest_secret),
        }
    }

    pub(crate) fn retention_margin_bytes(&self) -> usize {
        self.retention_margin_bytes
    }

    pub(crate) fn redact(&self, text: &str) -> String {
        let mut output = self.config.redact_text(text);
        if let Some(hook) = &self.hook
            && !output.is_empty()
        {
            output = hook.redact(&output);
        }
        output
    }
}

/// Stateful line/PEM-aware streaming redactor.
///
/// Complete lines are redacted as a unit, so known secrets and token patterns split across read
/// chunks are still detected. PEM private-key blocks are buffered until their end marker (or
/// stream end), and the optional hook's holdback keeps trailing bytes buffered. Pending memory is
/// bounded by the caller's stream capture budget.
struct StreamingRedactor {
    pipeline: RedactionPipeline,
    pending: String,
    in_pem_block: bool,
    truncated: bool,
    max_pending_bytes: usize,
}

impl StreamingRedactor {
    fn new(pipeline: RedactionPipeline, max_pending_bytes: usize) -> Self {
        Self {
            pipeline,
            pending: String::new(),
            in_pem_block: false,
            truncated: false,
            max_pending_bytes,
        }
    }

    fn push(&mut self, text: &str) -> String {
        if self.truncated {
            return String::new();
        }
        if !text.is_empty() {
            self.pending.push_str(text);
        }
        let mut output = String::new();
        loop {
            if self.in_pem_block {
                if self.take_complete_pem_block(&mut output) {
                    self.in_pem_block = false;
                    continue;
                }
                if self.pending.len() > self.max_pending_bytes {
                    self.pending.clear();
                    self.truncated = true;
                }
                break;
            }
            let Some(newline_index) = self.pending.find('\n') else {
                // Only an unterminated line/PEM block larger than the streaming budget stops
                // streaming; complete lines already present in a large read chunk must still be
                // redacted and emitted before applying the pending-buffer cap.
                if self.pending.len() > self.max_pending_bytes {
                    self.pending.clear();
                    self.truncated = true;
                }
                break;
            };
            let line: String = self.pending.drain(..=newline_index).collect();
            if starts_private_key_block(&line) && !private_key_block_closes(&line) {
                self.pending.insert_str(0, &line);
                self.in_pem_block = true;
                if self.pending.len() > self.max_pending_bytes {
                    self.pending.clear();
                    self.truncated = true;
                    break;
                }
                break;
            }
            output.push_str(&self.pipeline.redact(&line));
        }
        if self.truncated {
            self.pending.clear();
        }
        output
    }

    fn take_complete_pem_block(&mut self, output: &mut String) -> bool {
        let Some(end_marker) = self.pending.find("-----END ") else {
            return false;
        };
        let Some(closing) = self.pending[end_marker + "-----END ".len()..].find("-----") else {
            return false;
        };
        let end_index = end_marker + "-----END ".len() + closing + "-----".len();
        let line_end = self.pending[end_index..]
            .find('\n')
            .map_or(self.pending.len(), |offset| end_index + offset + 1);
        let mut block: String = self.pending.drain(..line_end).collect();
        if !block.is_empty() {
            block = self.pipeline.redact(&block);
            output.push_str(&block);
        }
        true
    }

    fn finish(&mut self) -> String {
        if self.truncated {
            self.pending.clear();
            return String::new();
        }
        let pending = std::mem::take(&mut self.pending);
        if pending.is_empty() {
            return String::new();
        }
        self.pipeline.redact(&pending)
    }
}

fn starts_private_key_block(line: &str) -> bool {
    line.contains("-----BEGIN ") && line.contains("PRIVATE KEY") && !line.contains("-----END ")
}

fn private_key_block_closes(text: &str) -> bool {
    text.contains("-----END ") && text.contains("PRIVATE KEY")
}

/// Shared counters between a pipe reader thread and the capture state.
#[derive(Debug, Default)]
pub(crate) struct StreamShared {
    pub(crate) discard: AtomicBool,
    pub(crate) total_bytes: AtomicU64,
}

impl StreamShared {
    pub(crate) fn should_send(&self) -> bool {
        !self.discard.load(Ordering::Relaxed)
    }

    pub(crate) fn record_bytes(&self, count: usize) {
        let count = u64::try_from(count).unwrap_or(0);
        self.total_bytes.fetch_add(count, Ordering::Relaxed);
    }

    pub(crate) fn request_discard(&self) {
        self.discard.store(true, Ordering::Relaxed);
    }
}

/// Bounded capture state for one output stream.
pub(crate) struct StreamCapture {
    stream: OutputStream,
    budget: usize,
    chunk_bytes: usize,
    raw: Vec<u8>,
    raw_truncated: bool,
    raw_budget: usize,
    decoder: LossyUtf8Decoder,
    redaction: RedactionPipeline,
    streaming: StreamingRedactor,
    streamed_bytes: usize,
    stream_truncated: bool,
    callback: Option<StreamCallback>,
    shared: Arc<StreamShared>,
}

impl StreamCapture {
    pub(crate) fn new(
        stream: OutputStream,
        budget: usize,
        chunk_bytes: usize,
        redaction: RedactionPipeline,
        callback: Option<StreamCallback>,
    ) -> (Self, Arc<StreamShared>) {
        let shared = Arc::new(StreamShared::default());
        let streaming = StreamingRedactor::new(redaction.clone(), budget);
        let raw_budget = budget.saturating_add(redaction.retention_margin_bytes());
        let capture = Self {
            stream,
            budget,
            chunk_bytes,
            raw: Vec::new(),
            raw_truncated: false,
            raw_budget,
            decoder: LossyUtf8Decoder::default(),
            redaction,
            streaming,
            streamed_bytes: 0,
            stream_truncated: false,
            callback,
            shared: Arc::clone(&shared),
        };
        (capture, shared)
    }

    pub(crate) fn feed(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if !self.raw_truncated {
            let remaining = self.raw_budget.saturating_sub(self.raw.len());
            if bytes.len() > remaining {
                self.raw.extend_from_slice(&bytes[..remaining]);
                self.raw_truncated = true;
            } else {
                self.raw.extend_from_slice(bytes);
            }
        }
        if let Some(callback) = self.callback.clone()
            && !self.stream_truncated
        {
            let decoded = self.decoder.push(bytes);
            let redacted = self.streaming.push(&decoded);
            self.emit(&redacted, &callback);
        }
        if self.raw_truncated {
            self.shared.request_discard();
        }
    }

    fn emit(&mut self, text: &str, callback: &StreamCallback) {
        if self.stream_truncated || text.is_empty() {
            return;
        }
        let remaining_budget = self.budget.saturating_sub(self.streamed_bytes);
        if remaining_budget == 0 {
            self.stream_truncated = true;
            self.shared.request_discard();
            return;
        }
        let limit = text.len().min(remaining_budget);
        let usable_end = if limit < text.len() {
            floor_char_boundary(text, limit)
        } else {
            text.len()
        };
        let mut start = 0usize;
        while start < usable_end {
            let mut chunk_end = (start + self.chunk_bytes).min(usable_end);
            chunk_end = floor_char_boundary(text, chunk_end);
            if chunk_end <= start {
                break;
            }
            let chunk_text = text[start..chunk_end].to_owned();
            self.streamed_bytes += chunk_text.len();
            callback(StreamChunk {
                stream: self.stream,
                text: chunk_text,
            });
            start = chunk_end;
        }
        if self.streamed_bytes >= self.budget || usable_end < text.len() || start < text.len() {
            self.stream_truncated = true;
            self.shared.request_discard();
        }
    }

    /// Compare a single machine-readable line before redaction without exposing
    /// the captured bytes. Discarded, incomplete or multi-line output cannot match.
    pub(crate) fn matches_line(&self, expected: &str) -> bool {
        let Some(line) = self.raw.strip_suffix(b"\n") else {
            return false;
        };
        !self.raw_truncated
            && self.raw.len() <= self.budget
            && self.shared.total_bytes.load(Ordering::Relaxed) == self.raw.len() as u64
            && !expected.contains(['\n', '\r'])
            && line.strip_suffix(b"\r").unwrap_or(line) == expected.as_bytes()
    }

    pub(crate) fn finish(mut self) -> BoundedOutput {
        if let Some(callback) = self.callback.clone()
            && !self.stream_truncated
        {
            let tail_decoded = self.decoder.finish();
            let mut redacted = self.streaming.push(&tail_decoded);
            redacted.push_str(&self.streaming.finish());
            self.emit(&redacted, &callback);
        }
        let total_bytes = self.shared.total_bytes.load(Ordering::Relaxed);
        let budget_u64 = u64::try_from(self.budget).unwrap_or(u64::MAX);
        let mut truncated = self.raw_truncated || total_bytes > budget_u64;
        let lossy = String::from_utf8_lossy(&self.raw);
        let redacted = self.redaction.redact(&lossy);
        let text = if truncated || redacted.len() > self.budget {
            truncated = true;
            truncate_with_marker(&redacted, self.budget)
        } else {
            redacted
        };
        BoundedOutput {
            bytes_captured: text.len(),
            text,
            bytes_total: total_bytes,
            truncated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const SENTINEL: &str = "TEST_StreamingSentinelValue_0123456789";

    fn pipeline_with_secret(secret: &str) -> RedactionPipeline {
        RedactionPipeline::new(&[secret.to_owned()], None)
    }

    #[test]
    fn output_caps_defaults_and_total_budget_are_deterministic() {
        let caps = OutputCaps::default();
        assert_eq!(caps.stdout_bytes, DEFAULT_STREAM_BYTES);
        assert_eq!(caps.stderr_bytes, DEFAULT_STREAM_BYTES);
        assert_eq!(caps.total_bytes, 2 * DEFAULT_STREAM_BYTES);
        assert_eq!(caps.stream_chunk_bytes, DEFAULT_STREAM_CHUNK_BYTES);
        assert_eq!(
            caps.effective_budgets(),
            (DEFAULT_STREAM_BYTES, DEFAULT_STREAM_BYTES)
        );

        let capped = OutputCaps::new(100, 80).with_total_bytes(120);
        assert_eq!(capped.effective_budgets(), (100, 20));

        let tiny = OutputCaps::new(100, 80).with_total_bytes(40);
        assert_eq!(tiny.effective_budgets(), (40, 0));

        assert!(OutputCaps::per_stream(10).validate().is_ok());
        assert!(
            OutputCaps::per_stream(10)
                .with_stream_chunk_bytes(0)
                .validate()
                .is_err()
        );
    }

    #[test]
    fn truncation_math_and_marker_fit_inside_cap() {
        let (capture, shared) = StreamCapture::new(
            OutputStream::Stdout,
            32,
            DEFAULT_STREAM_CHUNK_BYTES,
            pipeline_with_secret("unused"),
            None,
        );
        // Text is longer than the cap: marker is 12 bytes, so 20 content bytes remain.
        let input = "0123456789abcdefghijklmnopqrstuvwxyz".as_bytes();
        shared.record_bytes(input.len());
        let mut capture = capture;
        capture.feed(input);
        let output = capture.finish();
        assert!(output.truncated);
        assert_eq!(output.bytes_total, 36);
        assert_eq!(output.bytes_captured, output.text.len());
        assert!(output.bytes_captured <= 32);
        assert_eq!(output.text, "0123456789abcdefghij\n[truncated]");
        assert_eq!(output.bytes_captured, 32);

        let (mut capture, shared) = StreamCapture::new(
            OutputStream::Stderr,
            15,
            DEFAULT_STREAM_CHUNK_BYTES,
            pipeline_with_secret("unused"),
            None,
        );
        shared.record_bytes(20);
        capture.feed(b"abcdefghijklmnopqrst");
        let output = capture.finish();
        assert!(output.truncated);
        assert_eq!(output.text, "abc\n[truncated]");
        assert_eq!(output.bytes_captured, 15);
        assert_eq!(output.bytes_total, 20);

        // Exact fit is never truncated.
        let (mut capture, shared) = StreamCapture::new(
            OutputStream::Stdout,
            5,
            DEFAULT_STREAM_CHUNK_BYTES,
            pipeline_with_secret("unused"),
            None,
        );
        shared.record_bytes(5);
        capture.feed(b"hello");
        let output = capture.finish();
        assert!(!output.truncated);
        assert_eq!(output.text, "hello");
        assert_eq!(output.bytes_captured, 5);

        // Cap smaller than the marker keeps a boundary-safe prefix without a partial marker.
        let (mut capture, shared) = StreamCapture::new(
            OutputStream::Stdout,
            5,
            DEFAULT_STREAM_CHUNK_BYTES,
            pipeline_with_secret("unused"),
            None,
        );
        shared.record_bytes(10);
        capture.feed(b"abcdefghij");
        let output = capture.finish();
        assert!(output.truncated);
        assert_eq!(output.text, "abcde");
        assert_eq!(output.bytes_captured, 5);
    }

    #[test]
    fn truncation_respects_utf8_boundaries() {
        let input = "éééééééééé"; // 10 chars, 20 bytes
        // cap 16 leaves 4 content bytes after the 12-byte marker: two 2-byte chars.
        let (mut capture, shared) = StreamCapture::new(
            OutputStream::Stdout,
            16,
            DEFAULT_STREAM_CHUNK_BYTES,
            pipeline_with_secret("unused"),
            None,
        );
        shared.record_bytes(input.len());
        capture.feed(input.as_bytes());
        let output = capture.finish();
        assert!(output.truncated);
        assert_eq!(output.text, "éé\n[truncated]");
        assert_eq!(output.bytes_captured, 16);
        assert!(output.text.is_char_boundary(output.text.len()));

        // cap 15 => content budget 3 bytes, but each char is 2 bytes => keep only one char.
        let (mut capture, shared) = StreamCapture::new(
            OutputStream::Stdout,
            15,
            DEFAULT_STREAM_CHUNK_BYTES,
            pipeline_with_secret("unused"),
            None,
        );
        shared.record_bytes(input.len());
        capture.feed(input.as_bytes());
        let output = capture.finish();
        assert!(output.truncated);
        assert_eq!(output.text, "é\n[truncated]");
        assert_eq!(output.bytes_captured, 14);
        assert!(output.bytes_captured <= 15);

        // cap 13 => content budget 1 byte cannot fit a 2-byte char, marker only.
        let (mut capture, shared) = StreamCapture::new(
            OutputStream::Stdout,
            13,
            DEFAULT_STREAM_CHUNK_BYTES,
            pipeline_with_secret("unused"),
            None,
        );
        shared.record_bytes(input.len());
        capture.feed(input.as_bytes());
        let output = capture.finish();
        assert!(output.truncated);
        assert_eq!(output.text, TRUNCATION_MARKER);
        assert_eq!(output.bytes_captured, 12);

        // cap smaller than marker truncates at a char boundary without producing invalid UTF-8.
        let (mut capture, shared) = StreamCapture::new(
            OutputStream::Stdout,
            3,
            DEFAULT_STREAM_CHUNK_BYTES,
            pipeline_with_secret("unused"),
            None,
        );
        shared.record_bytes(input.len());
        capture.feed(input.as_bytes());
        let output = capture.finish();
        assert!(output.truncated);
        assert_eq!(output.text, "é");
        assert_eq!(output.bytes_captured, 2);
    }

    #[test]
    fn lossy_decoder_handles_split_multibyte_and_invalid_bytes() {
        let mut decoder = LossyUtf8Decoder::default();
        let bytes = "ěščř".as_bytes();
        let mut output = String::new();
        for byte in bytes.chunks(1) {
            output.push_str(&decoder.push(byte));
        }
        output.push_str(&decoder.finish());
        assert_eq!(output, "ěščř");

        let mut decoder = LossyUtf8Decoder::default();
        let mut output = decoder.push(&[0xFF, 0xFE, b'A']);
        output.push_str(&decoder.finish());
        assert_eq!(output, "\u{FFFD}\u{FFFD}A");

        let mut decoder = LossyUtf8Decoder::default();
        let partial = &"ě".as_bytes()[..1];
        let first = decoder.push(partial);
        assert_eq!(first, "");
        let second = decoder.push(&[0x9B]);
        assert_eq!(second, "ě");
        assert_eq!(decoder.finish(), "");

        let mut decoder = LossyUtf8Decoder::default();
        let _ = decoder.push(&"ě".as_bytes()[..1]);
        assert_eq!(decoder.finish(), "\u{FFFD}");
    }

    #[test]
    fn known_secret_crossing_cap_boundary_is_redacted_before_truncation() {
        let (mut capture, shared) = StreamCapture::new(
            OutputStream::Stdout,
            20,
            DEFAULT_STREAM_CHUNK_BYTES,
            pipeline_with_secret(SENTINEL),
            None,
        );
        let text = format!("abcdefgh{SENTINEL}tail");
        shared.record_bytes(text.len());
        capture.feed(text.as_bytes());
        let output = capture.finish();
        assert!(output.truncated);
        assert!(output.bytes_captured <= 20);
        assert!(!output.text.contains(SENTINEL));
        assert!(!output.text.contains("TEST_Streami"));
        assert_eq!(output.text, format!("abcdefgh{TRUNCATION_MARKER}"));
    }

    #[test]
    fn invalid_utf8_output_is_lossy_and_bounded() {
        let (mut capture, shared) = StreamCapture::new(
            OutputStream::Stdout,
            32,
            DEFAULT_STREAM_CHUNK_BYTES,
            pipeline_with_secret("unused"),
            None,
        );
        let raw = [b'o', b'k', b' ', 0xFF, 0xFE, b' ', 0xC4, 0x9B];
        shared.record_bytes(raw.len());
        capture.feed(&raw[..2]);
        capture.feed(&raw[2..]);
        let output = capture.finish();
        assert!(!output.truncated);
        assert_eq!(output.text, "ok \u{FFFD}\u{FFFD} ě");
        assert_eq!(output.bytes_total, 8);
        assert_eq!(output.bytes_captured, output.text.len());
    }

    #[test]
    fn redaction_applies_to_captured_and_streamed_output_with_split_chunks() {
        let (mut capture, shared) = StreamCapture::new(
            OutputStream::Stdout,
            1024,
            16,
            pipeline_with_secret(SENTINEL),
            None,
        );
        let text = format!("prefix {SENTINEL} suffix\n");
        shared.record_bytes(text.len());
        for chunk in text.as_bytes().chunks(3) {
            capture.feed(chunk);
        }
        let output = capture.finish();
        assert!(!output.text.contains(SENTINEL));
        assert!(output.text.contains("[REDACTED]"));
        assert_eq!(output.text, "prefix [REDACTED] suffix\n");
    }

    #[test]
    fn matching_stdout_keeps_userinfo_redacted_and_rejects_partial_or_multiple_values() {
        let expected = "ssh://git@host.invalid/owner/repo.git";
        for (text, cap, matches) in [
            (format!("{expected}\n"), 1024, true),
            (format!("{expected}\r\n"), 1024, true),
            (format!("{expected}\n"), 8, false),
            (format!("{expected}\n{expected}\n"), 1024, false),
            (format!("{expected}\nother"), 1024, false),
            (expected.to_owned(), 1024, false),
        ] {
            let (mut output, shared) = StreamCapture::new(
                OutputStream::Stdout,
                cap,
                16,
                pipeline_with_secret(SENTINEL),
                None,
            );
            shared.record_bytes(text.len());
            for chunk in text.as_bytes().chunks(4) {
                output.feed(chunk);
            }
            assert_eq!(output.matches_line(expected), matches);
            assert!(!output.matches_line("ssh://other@host.invalid/owner/repo.git"));
            let redacted = output.finish();
            assert!(!redacted.text.contains("git@"));
        }
    }

    #[test]
    fn streaming_redactor_handles_secret_split_at_every_boundary_and_bounds_chunks() {
        for split in 0..=SENTINEL.len() {
            let pipeline = pipeline_with_secret(SENTINEL);
            let mut stream = StreamingRedactor::new(pipeline, 1024);
            let mut emitted = String::new();
            let first = format!("before {}", &SENTINEL[..split]);
            emitted.push_str(&stream.push(&first));
            let remaining_secret = &SENTINEL[split..];
            emitted.push_str(&stream.push(&format!(
                "{remaining_secret} after and a very long tail line\n"
            )));
            emitted.push_str(&stream.finish());
            assert!(!emitted.contains(SENTINEL), "split at {split}: {emitted}");
            assert!(emitted.contains("[REDACTED]"));
            assert!(emitted.ends_with("after and a very long tail line\n"));
        }

        let redacted_chunks = Arc::new(Mutex::new(Vec::new()));
        let chunks_clone = Arc::clone(&redacted_chunks);
        let callback: StreamCallback = Arc::new(move |chunk: StreamChunk| {
            chunks_clone.lock().expect("lock chunks").push(chunk.text);
        });
        let (mut capture, shared) = StreamCapture::new(
            OutputStream::Stdout,
            512,
            19,
            pipeline_with_secret(SENTINEL),
            Some(callback),
        );
        let mut text = String::new();
        for index in 0..64 {
            let _ = std::fmt::Write::write_fmt(
                &mut text,
                format_args!("line-{index:02} {SENTINEL} some more words here\n"),
            );
        }
        shared.record_bytes(text.len());
        for chunk in text.as_bytes().chunks(7) {
            capture.feed(chunk);
        }
        let output = capture.finish();
        let chunks = redacted_chunks.lock().expect("lock chunks");
        let streamed: String = chunks.concat();
        assert!(!streamed.contains(SENTINEL));
        assert!(chunks.iter().all(|chunk| chunk.len() <= 19));
        assert!(chunks.iter().all(|chunk| !chunk.is_empty()));
        let streamed_bytes: usize = chunks.iter().map(String::len).sum();
        assert!(streamed_bytes <= 512);
        assert!(!output.text.contains(SENTINEL));
        assert!(output.truncated);
        assert!(output.bytes_captured <= 512);
        assert_eq!(output.bytes_total, text.len() as u64);
    }

    #[test]
    fn single_large_read_chunk_still_streams_complete_redacted_lines() {
        let chunks = Arc::new(Mutex::new(Vec::new()));
        let chunks_clone = Arc::clone(&chunks);
        let callback: StreamCallback = Arc::new(move |chunk: StreamChunk| {
            chunks_clone.lock().expect("lock chunks").push(chunk.text);
        });
        let (mut capture, shared) = StreamCapture::new(
            OutputStream::Stdout,
            1024,
            17,
            pipeline_with_secret(SENTINEL),
            Some(callback),
        );
        let mut text = String::new();
        for index in 0..120 {
            let _ = std::fmt::Write::write_fmt(
                &mut text,
                format_args!(
                    "line-{index:03} token={SENTINEL} tail-padding-abcdefghijklmnopqrstuvwxyz\n"
                ),
            );
        }
        assert!(text.len() > 1024, "fixture must exceed the pending cap");
        shared.record_bytes(text.len());
        capture.feed(text.as_bytes());
        let output = capture.finish();
        let chunks = chunks.lock().expect("lock chunks");
        assert!(!chunks.is_empty(), "complete lines in one read must stream");
        assert!(chunks.iter().all(|chunk| chunk.len() <= 17));
        assert!(chunks.iter().all(|chunk| !chunk.is_empty()));
        let streamed = chunks.concat();
        assert!(!streamed.contains(SENTINEL));
        assert!(streamed.contains("[REDACTED]"));
        let streamed_bytes: usize = chunks.iter().map(String::len).sum();
        assert!(streamed_bytes <= 1024);
        assert!(output.truncated);
        assert!(!output.text.contains(SENTINEL));
        assert_eq!(output.bytes_total, text.len() as u64);
    }

    #[test]
    fn streaming_redactor_buffers_pem_blocks_across_lines() {
        let pipeline = pipeline_with_secret("unused");
        let mut stream = StreamingRedactor::new(pipeline, 4096);
        let block = "-----BEGIN PRIVATE KEY-----\nTEST_PemLineOne\nTEST_PemLineTwo\n-----END PRIVATE KEY-----\nafter\n";
        let mut emitted = String::new();
        for chunk in block.as_bytes().chunks(5) {
            emitted.push_str(&stream.push(std::str::from_utf8(chunk).unwrap_or("")));
        }
        emitted.push_str(&stream.finish());
        assert!(!emitted.contains("TEST_PemLine"));
        assert!(emitted.contains("[REDACTED]"));
        assert!(emitted.ends_with("after\n"));
    }
}

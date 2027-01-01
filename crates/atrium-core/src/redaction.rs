//! Deterministic secret redaction primitives shared by the server, worker and CLI.
//!
//! The module is pure: it performs no I/O, reads no environment variables and uses no
//! asynchronous or database APIs. Callers apply redaction before persisting or emitting logs,
//! audit metadata, events, error details, prompts and artifacts.
//!
//! [`RedactionConfig::redact_text`] covers:
//!
//! - PEM private-key blocks (`-----BEGIN ... PRIVATE KEY-----` through the matching end marker);
//! - known Atrium/agent token prefixes (`atr_pat_`, `atr_agt_`, plus one-time invite/reset
//!   prefixes), GitHub tokens and common cloud/provider token shapes;
//! - `Bearer` and `Basic` authorization values;
//! - URL embedded userinfo credentials and connection-string secrets;
//! - sensitive key/value assignments (`password=...`, `token: ...`, `KEY=VALUE`, query
//!   parameters such as `?access_token=...`), including nested JSON-like text;
//! - `Authorization`, `Cookie`, `Set-Cookie`, `Proxy-Authorization` and API-key headers;
//! - caller-provided known secrets;
//! - control characters and optional bounded output.
//!
//! [`RedactionConfig::redact_json_value`] recursively redacts JSON objects and arrays. Keys are
//! matched case-insensitively (including camelCase and kebab/snake separators) and sensitive
//! values are replaced with the stable [`REDACTED`] marker.
//!
//! Redaction is deterministic and idempotent: applying it to already-redacted output produces
//! the same output. Non-secret text and context (hosts, paths, unchanged field names, ordinary
//! JSON fields) are preserved.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

/// Stable marker inserted wherever a secret is removed.
pub const REDACTED: &str = "[REDACTED]";
/// Descriptive alias of [`REDACTED`].
pub const REDACTED_MARKER: &str = REDACTED;
/// Default maximum nesting depth processed by JSON redaction.
pub const DEFAULT_MAX_JSON_DEPTH: usize = 64;
/// Suffix appended when bounded output is truncated.
pub const TRUNCATION_SUFFIX: &str = "…[truncated]";

/// Configuration for deterministic redaction.
///
/// The default configuration uses the [`REDACTED`] marker, scrubs control characters except
/// newline and tab, applies no output length cap and processes JSON up to
/// [`DEFAULT_MAX_JSON_DEPTH`] levels deep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactionConfig {
    marker: String,
    known_secrets: Vec<String>,
    max_chars: Option<usize>,
    max_json_depth: usize,
    scrub_control_chars: bool,
}

impl Default for RedactionConfig {
    fn default() -> Self {
        Self {
            marker: REDACTED.to_owned(),
            known_secrets: Vec::new(),
            max_chars: None,
            max_json_depth: DEFAULT_MAX_JSON_DEPTH,
            scrub_control_chars: true,
        }
    }
}

impl RedactionConfig {
    /// Creates the default configuration.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the replacement marker.
    ///
    /// An empty marker falls back to [`REDACTED`] so redacted output always carries a visible
    /// marker.
    #[must_use]
    pub fn with_marker(mut self, marker: impl Into<String>) -> Self {
        let marker = marker.into();
        self.marker = if marker.is_empty() {
            REDACTED.to_owned()
        } else {
            marker
        };
        self
    }

    /// Adds one known secret (for example a request token or loaded credential value).
    ///
    /// Empty values and values that would be rewritten inside the marker itself are ignored.
    #[must_use]
    pub fn with_known_secret(mut self, secret: impl Into<String>) -> Self {
        let secret = secret.into();
        if !secret.is_empty() {
            self.known_secrets.push(secret);
        }
        self
    }

    /// Adds several known secrets.
    #[must_use]
    pub fn with_known_secrets<I, S>(mut self, secrets: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for secret in secrets {
            self = self.with_known_secret(secret);
        }
        self
    }

    /// Caps redacted text to at most `max_chars` Unicode scalar values.
    #[must_use]
    pub const fn with_max_chars(mut self, max_chars: usize) -> Self {
        self.max_chars = Some(max_chars);
        self
    }

    /// Sets the maximum JSON recursion depth (clamped to at least `1`).
    #[must_use]
    pub fn with_max_json_depth(mut self, max_depth: usize) -> Self {
        self.max_json_depth = max_depth.max(1);
        self
    }

    /// Disables replacement of control characters in text output.
    #[must_use]
    pub const fn without_control_char_scrubbing(mut self) -> Self {
        self.scrub_control_chars = false;
        self
    }

    /// Returns the configured replacement marker.
    #[must_use]
    pub fn marker(&self) -> &str {
        &self.marker
    }

    /// Redacts free-form text using this configuration.
    #[must_use]
    pub fn redact_text(&self, input: &str) -> String {
        let prepared = PreparedRedaction::new(self);
        prepared.redact_text(input)
    }

    /// Recursively redacts a JSON value using this configuration.
    ///
    /// Sensitive object keys have their values replaced with the configured marker string (null
    /// values stay null and already-redacted markers are preserved). Other strings pass through
    /// text redaction. Nesting beyond the configured depth collapses to the marker.
    #[must_use]
    pub fn redact_json_value(&self, value: &Value) -> Value {
        let prepared = PreparedRedaction::new(self);
        prepared.redact_json(value, 0)
    }
}

/// Redacts free-form text using the default [`RedactionConfig`].
#[must_use]
pub fn redact_text(input: &str) -> String {
    RedactionConfig::default().redact_text(input)
}

/// Redacts free-form text using an explicit configuration.
#[must_use]
pub fn redact_text_with_config(input: &str, config: &RedactionConfig) -> String {
    config.redact_text(input)
}

/// Recursively redacts a JSON value using the default [`RedactionConfig`].
#[must_use]
pub fn redact_json_value(value: &Value) -> Value {
    RedactionConfig::default().redact_json_value(value)
}

/// Recursively redacts a JSON value using an explicit configuration.
#[must_use]
pub fn redact_json_value_with_config(value: &Value, config: &RedactionConfig) -> Value {
    config.redact_json_value(value)
}

/// Returns true when a field, header, query parameter or JSON key name denotes a secret.
///
/// Matching is case-insensitive and treats `-`, `.`, spaces and camelCase boundaries as word
/// separators. Non-secret identifiers such as `token_id`, `token_prefix`, `public_key` and
/// `password_policy` are intentionally not classified as secrets.
#[must_use]
pub fn is_sensitive_field_name(name: &str) -> bool {
    is_sensitive_key(name, false)
}

/// Scrubs control characters and truncates input to a bounded UTF-8-safe string.
///
/// Newlines and tabs are preserved; all other control characters are replaced with U+FFFD.
/// When truncation is required, [`TRUNCATION_SUFFIX`] is appended and the result never exceeds
/// `max_chars` Unicode scalar values.
#[must_use]
pub fn bound_text(input: &str, max_chars: usize) -> String {
    let scrubbed = scrub_control_chars(input);
    truncate_chars(&scrubbed, max_chars)
}

struct PreparedRedaction<'a> {
    config: &'a RedactionConfig,
    known_secrets: Vec<&'a str>,
}

impl<'a> PreparedRedaction<'a> {
    fn new(config: &'a RedactionConfig) -> Self {
        let marker = config.marker.as_str();
        let mut unique = BTreeSet::new();
        for secret in &config.known_secrets {
            if secret.is_empty() || secret == marker || marker.contains(secret.as_str()) {
                continue;
            }
            unique.insert(secret.as_str());
        }
        let mut known_secrets: Vec<&str> = unique.into_iter().collect();
        known_secrets
            .sort_by(|left, right| right.len().cmp(&left.len()).then_with(|| left.cmp(right)));
        Self {
            config,
            known_secrets,
        }
    }

    fn marker(&self) -> &str {
        &self.config.marker
    }

    fn redact_text(&self, input: &str) -> String {
        if input.is_empty() {
            return String::new();
        }
        let marker = self.marker();
        let mut text = redact_pem_blocks(input, marker);
        text = replace_known_secrets(&text, &self.known_secrets, marker);
        // Match literal secrets before scrubbing, then parse the exact text that
        // will be emitted. A CR after `pwd=` used to terminate the scan but was
        // replaced by a non-space character before a second pass on the server.
        if self.config.scrub_control_chars {
            text = scrub_control_chars(&text);
        }
        text = redact_url_credentials(&text, marker);
        text = redact_key_value_patterns(&text, marker);
        text = redact_token_patterns(&text, marker);
        if let Some(max_chars) = self.config.max_chars {
            text = truncate_chars(&text, max_chars);
        }
        text
    }

    fn redact_json(&self, value: &Value, depth: usize) -> Value {
        if depth > self.config.max_json_depth {
            return Value::String(self.marker().to_owned());
        }
        match value {
            Value::Object(map) => self.redact_json_object(map, depth),
            Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|item| self.redact_json(item, depth + 1))
                    .collect(),
            ),
            Value::String(text) => Value::String(self.redact_text(text)),
            other => other.clone(),
        }
    }

    fn redact_json_object(&self, map: &Map<String, Value>, depth: usize) -> Value {
        let marker = self.marker();
        let mut redacted = Map::new();
        for (key, value) in map {
            let safe_key = self.redact_text(key);
            let safe_value = if is_sensitive_field_name(key) {
                if value.is_null() {
                    Value::Null
                } else if matches!(value, Value::String(text) if text == marker) {
                    value.clone()
                } else {
                    Value::String(marker.to_owned())
                }
            } else {
                self.redact_json(value, depth + 1)
            };
            redacted.insert(safe_key, safe_value);
        }
        Value::Object(redacted)
    }
}

fn replace_known_secrets(input: &str, secrets: &[&str], marker: &str) -> String {
    let mut text = input.to_owned();
    for secret in secrets {
        if text.contains(secret) {
            text = text.replace(secret, marker);
        }
    }
    text
}

fn scrub_control_chars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_control() && !matches!(ch, '\n' | '\t') {
            out.push('\u{FFFD}');
        } else {
            out.push(ch);
        }
    }
    out
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_owned();
    }
    if max_chars == 0 {
        return String::new();
    }
    let suffix_chars = TRUNCATION_SUFFIX.chars().count();
    if max_chars <= suffix_chars {
        return input.chars().take(max_chars).collect();
    }
    let keep = max_chars - suffix_chars;
    let mut out: String = input.chars().take(keep).collect();
    out.push_str(TRUNCATION_SUFFIX);
    out
}

fn redact_pem_blocks(input: &str, marker: &str) -> String {
    const BEGIN: &str = "-----BEGIN ";
    const END: &str = "-----END ";
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    while let Some(relative) = input[cursor..].find(BEGIN) {
        let begin = cursor + relative;
        let label_start = begin + BEGIN.len();
        let line_end = input[label_start..]
            .find(['\r', '\n'])
            .map_or(input.len(), |offset| label_start + offset);
        let label = &input[label_start..line_end];
        if !label.contains("PRIVATE KEY") {
            let resume = label_start.min(input.len());
            out.push_str(&input[cursor..resume]);
            cursor = resume;
            continue;
        }
        out.push_str(&input[cursor..begin]);
        out.push_str(marker);
        let Some(end_relative) = input[line_end..].find(END) else {
            return out;
        };
        let end_start = line_end + end_relative + END.len();
        let Some(closing_relative) = input[end_start..].find("-----") else {
            return out;
        };
        cursor = end_start + closing_relative + "-----".len();
    }
    out.push_str(&input[cursor..]);
    out
}

fn redact_url_credentials(input: &str, marker: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    let mut search = 0usize;
    while let Some(relative) = input[search..].find("://") {
        let separator = search + relative;
        let scheme_start = find_scheme_start(bytes, separator);
        if scheme_start == separator || !bytes[scheme_start].is_ascii_alphabetic() {
            search = separator + 3;
            continue;
        }
        let authority_start = separator + 3;
        let authority_end = find_authority_end(input, authority_start);
        let authority = &input[authority_start..authority_end];
        if let Some(at_relative) = authority.rfind('@') {
            let at = authority_start + at_relative;
            let userinfo = &input[authority_start..at];
            if !userinfo.is_empty() && userinfo != marker {
                out.push_str(&input[cursor..authority_start]);
                out.push_str(marker);
                cursor = at;
            }
            search = authority_end.max(at + 1);
        } else {
            search = authority_end.max(authority_start);
        }
    }
    out.push_str(&input[cursor..]);
    out
}

fn find_scheme_start(bytes: &[u8], separator: usize) -> usize {
    let mut start = separator;
    while start > 0 {
        let byte = bytes[start - 1];
        if byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.') {
            start -= 1;
        } else {
            break;
        }
    }
    start
}

fn find_authority_end(input: &str, start: usize) -> usize {
    let bytes = input.as_bytes();
    let mut end = start;
    while end < bytes.len() {
        let byte = bytes[end];
        if byte.is_ascii_whitespace()
            || matches!(
                byte,
                b'/' | b'?' | b'#' | b'"' | b'\'' | b'`' | b'<' | b'>' | b',' | b';'
            )
        {
            break;
        }
        end += 1;
    }
    end
}

fn redact_key_value_patterns(input: &str, marker: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut copied = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if !(byte.is_ascii_alphabetic() || byte == b'_') {
            index += 1;
            continue;
        }
        if index > 0 && (bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_') {
            index += 1;
            continue;
        }
        let key_start = index;
        let mut key_end = index;
        while key_end < bytes.len() && is_key_char(bytes[key_end]) {
            key_end += 1;
        }
        let Some((separator_index, separator)) = find_assignment_separator(bytes, key_end) else {
            index = key_end;
            continue;
        };
        let key = &input[key_start..key_end];
        let query_context = key_start > 0 && matches!(bytes[key_start - 1], b'?' | b'&');
        if !is_sensitive_key(key, query_context) {
            index = key_end;
            continue;
        }
        let value_start = skip_horizontal_space(bytes, separator_index + 1);
        if value_start >= bytes.len() {
            break;
        }
        if input[value_start..].starts_with(marker) {
            index = value_start + marker.len();
            continue;
        }
        let header_like = separator == b':' && is_header_field_name(key);
        let (span_start, span_end, next_index) =
            find_value_span(input, value_start, header_like, query_context);
        if span_end > span_start && &input[span_start..span_end] != marker {
            out.push_str(&input[copied..span_start]);
            out.push_str(marker);
            copied = span_end;
        }
        index = next_index.max(index + 1);
    }
    out.push_str(&input[copied..]);
    out
}

fn find_assignment_separator(bytes: &[u8], key_end: usize) -> Option<(usize, u8)> {
    let mut position = key_end;
    if position < bytes.len() && matches!(bytes[position], b'"' | b'\'') {
        position += 1;
    }
    position = skip_horizontal_space(bytes, position);
    if position >= bytes.len() || !matches!(bytes[position], b'=' | b':') {
        return None;
    }
    if bytes[position] == b':'
        && position + 2 < bytes.len()
        && bytes[position + 1] == b'/'
        && bytes[position + 2] == b'/'
    {
        return None;
    }
    Some((position, bytes[position]))
}

fn skip_horizontal_space(bytes: &[u8], mut position: usize) -> usize {
    while position < bytes.len() && matches!(bytes[position], b' ' | b'\t') {
        position += 1;
    }
    position
}

fn find_value_span(
    input: &str,
    value_start: usize,
    header_like: bool,
    query_context: bool,
) -> (usize, usize, usize) {
    let bytes = input.as_bytes();
    match bytes[value_start] {
        quote @ (b'"' | b'\'' | b'`') => {
            let content_start = value_start + 1;
            match find_closing_quote(bytes, content_start, quote) {
                Some(close) => (content_start, close, close + 1),
                None => (content_start, bytes.len(), bytes.len()),
            }
        }
        b'{' | b'[' => {
            let end = find_balanced_end(input, value_start).unwrap_or(bytes.len());
            (value_start, end, end)
        }
        _ => {
            let mut end = find_unquoted_value_end(bytes, value_start, header_like, query_context);
            if !header_like {
                end = extend_authorization_scheme_end(input, value_start, end);
            }
            (value_start, end, end)
        }
    }
}

fn find_closing_quote(bytes: &[u8], start: usize, quote: u8) -> Option<usize> {
    let mut index = start;
    let mut escaped = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if escaped {
            escaped = false;
        } else if byte == b'\\' {
            escaped = true;
        } else if byte == quote {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn find_balanced_end(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut stack = Vec::new();
    let mut index = start;
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active_quote) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == active_quote {
                quote = None;
            }
        } else {
            match byte {
                b'"' | b'\'' | b'`' => quote = Some(byte),
                b'{' => stack.push(b'}'),
                b'[' => stack.push(b']'),
                b'}' | b']' => {
                    if stack.pop() != Some(byte) {
                        return None;
                    }
                    if stack.is_empty() {
                        return Some(index + 1);
                    }
                }
                _ => {}
            }
        }
        index += 1;
    }
    None
}

fn find_unquoted_value_end(
    bytes: &[u8],
    start: usize,
    header_like: bool,
    query_context: bool,
) -> usize {
    let mut end = start;
    while end < bytes.len() {
        let byte = bytes[end];
        if header_like {
            if matches!(byte, b'\r' | b'\n' | b'"' | b'\'' | b'`') {
                break;
            }
        } else if byte.is_ascii_whitespace()
            || matches!(
                byte,
                b'&' | b';' | b',' | b'"' | b'\'' | b'`' | b'}' | b']' | b')' | b'<' | b'>'
            )
        {
            break;
        }
        if query_context && byte == b'#' {
            break;
        }
        end += 1;
    }
    end
}

fn extend_authorization_scheme_end(input: &str, start: usize, current_end: usize) -> usize {
    let bytes = input.as_bytes();
    for scheme in ["bearer", "basic"] {
        if !starts_with_ignore_ascii_case(input, start, scheme) {
            continue;
        }
        let after_scheme = start + scheme.len();
        if after_scheme >= bytes.len() || !bytes[after_scheme].is_ascii_whitespace() {
            continue;
        }
        let token_start = skip_horizontal_space(bytes, after_scheme);
        if token_start >= bytes.len() {
            continue;
        }
        let mut end = token_start;
        while end < bytes.len() && is_auth_token_char(bytes[end]) {
            end += 1;
        }
        if end > token_start {
            return end.max(current_end);
        }
    }
    current_end
}

fn is_key_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
}

fn is_token_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')
}

fn is_auth_token_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(byte, b'_' | b'-' | b'.' | b'~' | b'+' | b'/' | b'=' | b'%')
}

fn redact_token_patterns(input: &str, marker: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut copied = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        if let Some((span_start, span_end)) = match_secret_token(input, index, marker) {
            out.push_str(&input[copied..span_start]);
            out.push_str(marker);
            copied = span_end;
            index = span_end;
            continue;
        }
        index += 1;
    }
    out.push_str(&input[copied..]);
    out
}

fn match_secret_token(input: &str, index: usize, marker: &str) -> Option<(usize, usize)> {
    if let Some(end) = match_prefixed_token(input, index) {
        return Some((index, end));
    }
    if let Some(end) = match_jwt(input, index) {
        return Some((index, end));
    }
    if let Some(end) = match_cloud_token(input, index) {
        return Some((index, end));
    }
    if let Some(span) = match_authorization_scheme(input, index, marker) {
        return Some(span);
    }
    None
}

fn match_prefixed_token(input: &str, index: usize) -> Option<usize> {
    const PREFIXES: &[(&str, usize)] = &[
        ("github_pat_", 8),
        ("atr_pat_", 1),
        ("atr_agt_", 1),
        ("atr_ses_", 1),
        ("atr_inv_", 1),
        ("atr_rst_", 1),
        ("ghp_", 4),
        ("gho_", 4),
        ("ghu_", 4),
        ("ghs_", 4),
        ("ghr_", 4),
        ("gha_", 4),
        ("xoxb-", 6),
        ("xoxp-", 6),
        ("xoxa-", 6),
        ("xoxr-", 6),
        ("sk_live_", 8),
        ("sk_test_", 8),
        ("rk_live_", 8),
        ("rk_test_", 8),
        ("glpat-", 8),
        ("npm_", 12),
        ("pypi-", 12),
        ("hf_", 12),
        ("sk-", 16),
    ];
    if !is_word_boundary_before(input.as_bytes(), index) {
        return None;
    }
    let rest = input.get(index..)?;
    for (prefix, min_body) in PREFIXES {
        if !rest.starts_with(prefix) {
            continue;
        }
        let body_start = index + prefix.len();
        let bytes = input.as_bytes();
        let mut end = body_start;
        while end < bytes.len() && is_token_char(bytes[end]) {
            end += 1;
        }
        if end - body_start >= *min_body {
            return Some(end);
        }
    }
    None
}

fn is_word_boundary_before(bytes: &[u8], index: usize) -> bool {
    index == 0 || !(bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_')
}

fn match_jwt(input: &str, index: usize) -> Option<usize> {
    let rest = input.get(index..)?;
    if !rest.starts_with("eyJ") || !is_word_boundary_before(input.as_bytes(), index) {
        return None;
    }
    let bytes = input.as_bytes();
    let mut end = index;
    let mut dots = 0usize;
    let mut segment_len = 0usize;
    let mut valid_segments = true;
    while end < bytes.len() {
        let byte = bytes[end];
        if byte == b'.' {
            if segment_len == 0 {
                valid_segments = false;
            }
            dots += 1;
            segment_len = 0;
            end += 1;
        } else if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-') {
            segment_len += 1;
            end += 1;
        } else {
            break;
        }
    }
    if dots == 2 && valid_segments && segment_len > 0 && end - index >= 20 {
        Some(end)
    } else {
        None
    }
}

fn match_cloud_token(input: &str, index: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    if !is_word_boundary_before(bytes, index) {
        return None;
    }
    let rest = input.get(index..)?;
    let (min_total, matched) = if rest.starts_with("AKIA") || rest.starts_with("ASIA") {
        (20usize, 4usize)
    } else if rest.starts_with("AIza") {
        (24usize, 4usize)
    } else {
        return None;
    };
    let mut end = index + matched;
    while end < bytes.len() && is_token_char(bytes[end]) {
        end += 1;
    }
    if end - index >= min_total {
        Some(end)
    } else {
        None
    }
}

fn match_authorization_scheme(input: &str, index: usize, marker: &str) -> Option<(usize, usize)> {
    let bytes = input.as_bytes();
    if !is_word_boundary_before(bytes, index) {
        return None;
    }
    for (scheme, minimum) in [("bearer", 6usize), ("basic", 8usize)] {
        if !starts_with_ignore_ascii_case(input, index, scheme) {
            continue;
        }
        let after_scheme = index + scheme.len();
        if after_scheme >= bytes.len() || !bytes[after_scheme].is_ascii_whitespace() {
            continue;
        }
        let token_start = skip_horizontal_space(bytes, after_scheme);
        if token_start >= bytes.len() {
            continue;
        }
        let Some((content_start, content_end, _)) = find_auth_credential_span(input, token_start)
        else {
            continue;
        };
        if content_end <= content_start {
            continue;
        }
        let credential = &input[content_start..content_end];
        if credential == marker || credential.len() < minimum {
            continue;
        }
        if scheme == "basic" && !looks_like_basic_credential(credential) {
            continue;
        }
        return Some((content_start, content_end));
    }
    None
}

fn starts_with_ignore_ascii_case(input: &str, index: usize, needle: &str) -> bool {
    input
        .as_bytes()
        .get(index..index + needle.len())
        .is_some_and(|slice| slice.eq_ignore_ascii_case(needle.as_bytes()))
}

fn find_auth_credential_span(input: &str, start: usize) -> Option<(usize, usize, usize)> {
    let bytes = input.as_bytes();
    let first = *bytes.get(start)?;
    if matches!(first, b'"' | b'\'' | b'`') {
        let content_start = start + 1;
        let close = find_closing_quote(bytes, content_start, first)?;
        return Some((content_start, close, close + 1));
    }
    let mut end = start;
    while end < bytes.len() && is_auth_token_char(bytes[end]) {
        end += 1;
    }
    Some((start, end, end))
}

fn looks_like_basic_credential(value: &str) -> bool {
    let bytes = value.as_bytes();
    let has_digit = bytes.iter().any(u8::is_ascii_digit);
    let has_symbol = bytes
        .iter()
        .any(|byte| matches!(byte, b'+' | b'/' | b'=' | b'_' | b'-'));
    let uppercase = bytes
        .iter()
        .filter(|byte| byte.is_ascii_uppercase())
        .count();
    has_digit || has_symbol || uppercase >= 2
}

fn normalize_key(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut last_was_separator = false;
    for ch in name.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            last_was_separator = false;
        } else if !out.is_empty() && !last_was_separator {
            out.push('_');
            last_was_separator = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

fn compact_key(normalized: &str) -> String {
    normalized.chars().filter(|ch| *ch != '_').collect()
}

fn is_sensitive_key(name: &str, query_context: bool) -> bool {
    let normalized = normalize_key(name);
    if normalized.is_empty() {
        return false;
    }
    let compact = compact_key(&normalized);
    if is_sensitive_exact(&normalized, &compact) {
        return true;
    }
    if is_sensitive_suffix(&compact) {
        return true;
    }
    for wrapper in ["hash", "salt", "digest", "value", "ciphertext", "header"] {
        if let Some(base) = compact.strip_suffix(wrapper)
            && !base.is_empty()
            && (is_sensitive_exact(base, base) || is_sensitive_suffix(base))
        {
            return true;
        }
    }
    query_context && is_query_sensitive(&compact)
}

fn is_sensitive_exact(normalized: &str, compact: &str) -> bool {
    const NORMALIZED_EXACT: &[&str] = &[
        "password",
        "passwd",
        "pwd",
        "passphrase",
        "secret",
        "client_secret",
        "secret_key",
        "secret_access_key",
        "api_key",
        "apikey",
        "x_api_key",
        "token",
        "access_token",
        "refresh_token",
        "id_token",
        "auth_token",
        "bearer_token",
        "session_token",
        "csrf_token",
        "xsrf_token",
        "x_csrf_token",
        "x_xsrf_token",
        "authorization",
        "proxy_authorization",
        "cookie",
        "set_cookie",
        "credential",
        "credentials",
        "private_key",
        "access_key",
        "access_key_id",
        "aws_access_key_id",
        "aws_secret_access_key",
        "signing_key",
        "encryption_key",
        "hmac_key",
        "master_key",
        "auth_key",
        "session",
        "csrf",
        "xsrf",
    ];
    const COMPACT_EXACT: &[&str] = &[
        "password",
        "passwd",
        "pwd",
        "passphrase",
        "secret",
        "clientsecret",
        "secretkey",
        "secretaccesskey",
        "apikey",
        "xapikey",
        "token",
        "accesstoken",
        "refreshtoken",
        "idtoken",
        "authtoken",
        "bearertoken",
        "sessiontoken",
        "csrftoken",
        "xsrftoken",
        "authorization",
        "proxyauthorization",
        "cookie",
        "setcookie",
        "credential",
        "credentials",
        "privatekey",
        "accesskey",
        "accesskeyid",
        "awsaccesskeyid",
        "awssecretaccesskey",
        "signingkey",
        "encryptionkey",
        "hmackey",
        "masterkey",
        "authkey",
        "session",
        "csrf",
        "xsrf",
    ];
    NORMALIZED_EXACT.contains(&normalized) || COMPACT_EXACT.contains(&compact)
}

fn is_sensitive_suffix(compact: &str) -> bool {
    const SUFFIXES: &[&str] = &[
        "password",
        "passwd",
        "pwd",
        "passphrase",
        "secret",
        "token",
        "apikey",
        "privatekey",
        "accesskey",
        "accesskeyid",
        "secretkey",
        "credential",
        "credentials",
        "authorization",
        "cookie",
        "session",
        "signingkey",
        "encryptionkey",
        "hmackey",
        "masterkey",
        "authkey",
        "csrf",
        "xsrf",
    ];
    SUFFIXES.iter().any(|suffix| compact.ends_with(suffix))
}

fn is_query_sensitive(compact: &str) -> bool {
    matches!(
        compact,
        "key" | "code" | "sig" | "auth" | "signature" | "ticket" | "policy" | "credential"
    )
}

fn is_header_field_name(name: &str) -> bool {
    let normalized = normalize_key(name);
    matches!(
        normalized.as_str(),
        "authorization"
            | "proxy_authorization"
            | "cookie"
            | "set_cookie"
            | "x_api_key"
            | "api_key"
            | "apikey"
            | "x_auth_token"
            | "x_csrf_token"
            | "x_xsrf_token"
            | "x_session_token"
            | "x_access_token"
            | "x_secret"
            | "x_amz_security_token"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PAT: &str = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
    const AGT: &str = "atr_agt_TEST_0123456789abcdefghijklmnopqrstuvwxyz";

    fn assert_no_secret(output: &str, secret: &str) {
        assert!(
            !output.contains(secret),
            "expected secret to be redacted from: {output}"
        );
    }

    #[test]
    fn preserves_ordinary_identifiers_that_embed_token_prefixes() {
        for value in [
            "atrium/task-0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03",
            "risk-assessment-for-the-release-candidate",
            "disk-usage-report-0123456789",
            "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz",
        ] {
            let output = redact_text(value);
            if value.starts_with("atr_pat_") {
                assert_eq!(output, REDACTED);
            } else {
                assert_eq!(output, value);
            }
        }
    }

    #[test]
    fn redacts_atrium_tokens_and_is_idempotent() {
        let input = format!("pat={PAT} agt={AGT} end");
        let output = redact_text(&input);
        assert_no_secret(&output, PAT);
        assert_no_secret(&output, AGT);
        assert!(output.contains("pat=[REDACTED] agt=[REDACTED] end"));
        assert_eq!(redact_text(&output), output);
    }

    #[test]
    fn redacts_github_and_cloud_provider_tokens() {
        let github = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";
        let github_fine = "github_pat_11ABCDEFG_0123456789abcdefghijklmnopqrstuvwxyz";
        let aws = "AKIAIOSFODNN7EXAMPLE";
        let slack = concat!("xox", "b-123456789012-abcdefghijklmnop");
        let openai = "sk-1234567890abcdefghijklmnopqrstuv";
        let input = format!("a {github} b {github_fine} c {aws} d {slack} e {openai} f");
        let output = redact_text(&input);
        for secret in [github, github_fine, aws, slack, openai] {
            assert_no_secret(&output, secret);
        }
        assert!(output.starts_with(&format!("a {REDACTED} b {REDACTED}")));
        assert!(output.ends_with(" f"));
        assert_eq!(redact_text(&output), output);
    }

    #[test]
    fn redacts_jwt_bearer_and_basic_credentials() {
        let basic = "dXNlcjpwYXNzd29yZA==";
        let bearer = "Bearer TEST_BearerToken_123";
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.c2lnbmF0dXJlMTIzNDU2";
        let input = format!("auth {bearer} basic Basic {basic} jwt {jwt} done");
        let output = redact_text(&input);
        assert_no_secret(&output, "TEST_BearerToken_123");
        assert_no_secret(&output, basic);
        assert_no_secret(&output, jwt);
        assert!(output.contains(&format!("Bearer {REDACTED}")));
        assert!(output.contains(&format!("Basic {REDACTED}")));
        assert_eq!(redact_text(&output), output);
    }

    #[test]
    fn redacts_authorization_cookie_and_api_key_headers() {
        let input = concat!(
            "Authorization: Bearer TEST_HeaderSecret123\r\n",
            "Cookie: atrium_session=TEST_SessionValue; atrium_csrf=TEST_CsrfValue\r\n",
            "Set-Cookie: atrium_session=TEST_NewSession; Path=/; HttpOnly\r\n",
            "X-Api-Key: TEST_ApiKeyValue\r\n",
            "X-Request-Id: req-123\r\n"
        );
        let output = redact_text(input);
        for secret in [
            "TEST_HeaderSecret123",
            "TEST_SessionValue",
            "TEST_CsrfValue",
            "TEST_NewSession",
            "TEST_ApiKeyValue",
        ] {
            assert_no_secret(&output, secret);
        }
        assert!(output.contains("Authorization: [REDACTED]"));
        assert!(output.contains("X-Request-Id: req-123"));
        assert_eq!(redact_text(&output), output);
    }

    #[test]
    fn redacts_env_assignments_queries_and_connection_strings() {
        let input = concat!(
            "DATABASE_PASSWORD=hunter2 OPENAI_API_KEY=TEST_KeyValue ",
            "PASSWORD=\"two words\" token=abc123 ",
            "url https://example.test/cb?code=TEST_Code&state=keep&access_token=TEST_QueryToken ",
            "Server=db;User Id=sa;Password=TEST_SqlPassword;Encrypt=true"
        );
        let output = redact_text(input);
        for secret in [
            "hunter2",
            "TEST_KeyValue",
            "two words",
            "abc123",
            "TEST_Code",
            "TEST_QueryToken",
            "TEST_SqlPassword",
        ] {
            assert_no_secret(&output, secret);
        }
        assert!(output.contains("state=keep"));
        assert!(output.contains("Server=db;User Id=sa;Password=[REDACTED];Encrypt=true"));
        assert_eq!(redact_text(&output), output);
    }

    #[test]
    fn redacts_url_credentials_but_preserves_host_path_and_query_context() {
        let input = concat!(
            "postgres://atrium:TEST_DbPassword@db.internal:5432/atrium?sslmode=require ",
            "https://user:TEST_UrlPassword@example.test/path"
        );
        let output = redact_text(input);
        assert_no_secret(&output, "TEST_DbPassword");
        assert_no_secret(&output, "TEST_UrlPassword");
        assert_eq!(
            output,
            "postgres://[REDACTED]@db.internal:5432/atrium?sslmode=require https://[REDACTED]@example.test/path"
        );
        assert_eq!(redact_text(&output), output);
    }

    #[test]
    fn redacts_pem_private_key_blocks_and_unterminated_blocks() {
        let block = "-----BEGIN RSA PRIVATE KEY-----\nTEST_PemSecretLine1\nTEST_PemSecretLine2\n-----END RSA PRIVATE KEY-----";
        let input = format!("before\n{block}\nafter");
        let output = redact_text(&input);
        assert_no_secret(&output, "TEST_PemSecretLine");
        assert_eq!(output, "before\n[REDACTED]\nafter");
        assert_eq!(redact_text(&output), output);

        let unterminated = "-----BEGIN PRIVATE KEY-----\nTEST_UnterminatedSecret";
        let output = redact_text(unterminated);
        assert_no_secret(&output, "TEST_UnterminatedSecret");
        assert_eq!(output, REDACTED);
    }

    #[test]
    fn preserves_public_pem_certificates_and_ordinary_text() {
        let input = "-----BEGIN CERTIFICATE-----\nPUBLIC_CERT_DATA\n-----END CERTIFICATE-----";
        assert_eq!(redact_text(input), input);
        let prose = "login failed for alice@example.test from 10.0.0.4 (attempt 2)";
        assert_eq!(redact_text(prose), prose);
    }

    #[test]
    fn redacts_json_sensitive_keys_recursively_and_preserves_non_secret_data() {
        let value = json!({
            "email": "alice@example.test",
            "password": "TEST_PasswordValue",
            "nested": {
                "access_token": "TEST_NestedToken",
                "apiKey": "TEST_ApiKey",
                "public_key": "PUBLIC_KEY_VALUE",
                "password_policy": "min-12",
                "details": ["keep", {"clientSecret": "TEST_ClientSecret", "count": 2}]
            },
            "Authorization": "Bearer TEST_JsonBearer",
            "token_prefix": "prefix-value",
            "token_id": "id-value",
            "note": "connect postgres://u:TEST_NotePassword@host/db"
        });
        let redacted = redact_json_value(&value);
        let text = serde_json::to_string(&redacted).expect("serialize redacted value");
        for secret in [
            "TEST_PasswordValue",
            "TEST_NestedToken",
            "TEST_ApiKey",
            "TEST_ClientSecret",
            "TEST_JsonBearer",
            "TEST_NotePassword",
        ] {
            assert_no_secret(&text, secret);
        }
        assert_eq!(redacted["email"], "alice@example.test");
        assert_eq!(redacted["nested"]["public_key"], "PUBLIC_KEY_VALUE");
        assert_eq!(redacted["nested"]["password_policy"], "min-12");
        assert_eq!(redacted["nested"]["details"][0], "keep");
        assert_eq!(redacted["nested"]["details"][1]["count"], 2);
        assert_eq!(redacted["token_prefix"], "prefix-value");
        assert_eq!(redacted["token_id"], "id-value");
        assert_eq!(redacted["password"], "[REDACTED]");
        assert_eq!(
            redacted["nested"]["details"][1]["clientSecret"],
            "[REDACTED]"
        );
        assert_eq!(redact_json_value(&redacted), redacted);
    }

    #[test]
    fn redacts_json_nested_objects_under_sensitive_keys_and_handles_null_and_depth() {
        let value = json!({
            "password": {"nested": "TEST_Secret"},
            "nullable_secret": null,
            "deep": {"a": {"b": {"c": "TEST_Deep"}}}
        });
        let redacted = redact_json_value(&value);
        assert_eq!(redacted["password"], "[REDACTED]");
        assert!(redacted["nullable_secret"].is_null());
        assert_eq!(redacted["deep"]["a"]["b"]["c"], "TEST_Deep");

        let shallow = RedactionConfig::new().with_max_json_depth(2);
        let redacted = shallow.redact_json_value(&value);
        assert_eq!(redacted["deep"]["a"]["b"], "[REDACTED]");
        assert_eq!(redacted["password"], "[REDACTED]");
    }

    #[test]
    fn redacts_known_secrets_and_handles_overlap_and_marker_safety() {
        let config = RedactionConfig::new().with_known_secrets([
            "TEST_LongSecretValue",
            "TEST_LongSecret",
            "REDACTED",
            "",
        ]);
        let input = "values TEST_LongSecretValue and TEST_LongSecret and REDACTED remain safe";
        let output = config.redact_text(input);
        assert_no_secret(&output, "TEST_LongSecret");
        assert_eq!(
            output,
            "values [REDACTED] and [REDACTED] and REDACTED remain safe"
        );
        assert_eq!(config.redact_text(&output), output);
    }

    #[test]
    fn custom_marker_is_stable_and_idempotent() {
        let config = RedactionConfig::new().with_marker("***");
        let output = config.redact_text("Authorization: Bearer TEST_Token and password=TEST_Pass");
        assert_no_secret(&output, "TEST_Token");
        assert_no_secret(&output, "TEST_Pass");
        assert!(output.contains("***"));
        assert_eq!(config.redact_text(&output), output);
        assert_eq!(RedactionConfig::new().with_marker("").marker(), REDACTED);
    }

    #[test]
    fn scrubs_control_characters_and_bounds_utf8_safely() {
        let input = "line1\n\tline2\r\u{0000}\u{001b}[31m\u{007f}";
        let output = redact_text(input);
        assert!(output.starts_with("line1\n\tline2"));
        assert!(output.contains('\u{FFFD}'));
        assert!(!output.contains('\u{0000}'));
        assert!(!output.contains('\u{001b}'));
        assert!(output.is_char_boundary(output.len()));

        let bounded = RedactionConfig::new()
            .with_max_chars(14)
            .redact_text("ěščřžýáíéúů hello");
        assert_eq!(bounded.chars().count(), 14);
        assert!(bounded.ends_with(TRUNCATION_SUFFIX));
        assert_eq!(
            RedactionConfig::new()
                .with_max_chars(14)
                .redact_text(&bounded),
            bounded
        );
        assert_eq!(bound_text("abc\u{0007}def", 100), "abc\u{FFFD}def");
        assert_eq!(bound_text("abcdef", 3).chars().count(), 3);
        assert_eq!(bound_text("abcdef", 0), "");
        let raw = RedactionConfig::new()
            .without_control_char_scrubbing()
            .redact_text("a\u{0007}b");
        assert_eq!(raw, "a\u{0007}b");
    }

    #[test]
    fn control_char_scrubbing_does_not_expose_a_value_until_the_next_pass() {
        for separator in ["\r", "\u{000b}", "\u{000c}"] {
            let input = format!("pwd={separator}TEST_ControlValue keep");
            let output = redact_text(&input);
            assert_eq!(output, "pwd=[REDACTED] keep");
            assert_eq!(redact_text(&output), output);
        }
        let config = RedactionConfig::new().with_known_secret("line\rbreak");
        assert_eq!(config.redact_text("a line\rbreak b"), "a [REDACTED] b");
        let header = "Authorization: Bearer TEST_Value\r\nHost: localhost";
        assert_eq!(
            config.redact_text(header),
            "Authorization: [REDACTED]\nHost: localhost"
        );
    }

    #[test]
    fn handles_malformed_and_empty_input_without_panicking() {
        for input in [
            "",
            "=",
            "password=",
            "password=\"unterminated",
            "Authorization:",
            "atr_pat_",
            "https://",
            "postgres://user:pass@",
            "-----BEGIN PRIVATE KEY-----",
            "{\"password\": {\"unterminated\": [1, 2",
            "ěščř password=秘密 token=\"隐藏\"",
        ] {
            let output = redact_text(input);
            assert_eq!(redact_text(&output), output, "idempotence for {input:?}");
        }
        assert_eq!(redact_text(""), "");
    }

    #[test]
    fn redacts_quoted_json_text_and_structured_values_in_free_text() {
        let input = r#"{"password":"TEST_RawPass","keep":"visible","secret":{"a":1}}"#;
        let output = redact_text(input);
        assert_no_secret(&output, "TEST_RawPass");
        assert!(!output.contains("\"a\":1"));
        assert!(output.contains("\"keep\":\"visible\""));
        assert_eq!(redact_text(&output), output);
    }

    #[test]
    fn redacts_cli_flags_and_env_style_variables() {
        let input = "--password=TEST_FlagPass --api-key=TEST_ApiFlag DB_SECRET=TEST_DbSecret HTTP_AUTHORIZATION=Bearer TEST_EnvBearerSecret keep=value";
        let output = redact_text(input);
        for secret in [
            "TEST_FlagPass",
            "TEST_ApiFlag",
            "TEST_DbSecret",
            "TEST_EnvBearerSecret",
        ] {
            assert_no_secret(&output, secret);
        }
        assert!(output.contains("keep=value"));
        assert!(output.contains("--password=[REDACTED]"));
        assert!(output.contains("DB_SECRET=[REDACTED]"));
        assert_eq!(redact_text(&output), output);
    }

    #[test]
    fn sensitive_field_name_classification_is_precise() {
        for name in [
            "password",
            "Password",
            "user_password",
            "apiKey",
            "X-API-Key",
            "access_token",
            "clientSecret",
            "private_key",
            "Authorization",
            "Set-Cookie",
            "atrium_session",
            "password_hash",
            "token_hash",
            "client_secret_value",
            "authorization_header",
        ] {
            assert!(is_sensitive_field_name(name), "{name} should be sensitive");
        }
        for name in [
            "token_id",
            "token_prefix",
            "token_type",
            "password_policy",
            "public_key",
            "public_key_hash",
            "secret_name",
            "max_tokens",
            "email",
            "display_name",
        ] {
            assert!(
                !is_sensitive_field_name(name),
                "{name} should not be sensitive"
            );
        }
    }
}

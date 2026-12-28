//! Optional bounded escalation to a stronger approved model after a substantive failure.
//!
//! Escalation is disabled by default. When a project opts in, the shared rule allows at most one
//! escalation transition per task and only after a new, task-attributable failure hypothesis is
//! available while an approved model, execution capacity and remaining budget are all present.
//! Infrastructure failures, review rejections and retry-limit exhaustion never escalate, so the
//! existing infrastructure/attempt budgets and review-feedback limits stay authoritative.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::failure::FailureClass;

/// Stable persisted reason label for an accepted escalation.
pub const ESCALATION_REASON_NEW_HYPOTHESIS: &str = "new_hypothesis_after_substantive_failure";
/// Maximum accepted model reference length.
pub const MAX_ESCALATION_MODEL_CHARS: usize = 256;
/// Maximum accepted hypothesis length.
pub const MAX_ESCALATION_HYPOTHESIS_CHARS: usize = 256;
/// Maximum accepted estimated escalation cost in micro-units (fits PostgreSQL `bigint`).
pub const MAX_ESCALATION_COST_MICROS: u64 = 9_223_372_036_854_775_807;

/// Optional project escalation policy parsed from `projects.settings.escalation`.
///
/// The zero/default value is disabled: projects without an escalation block never escalate.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscalationPolicy {
    /// Master switch; defaults to `false`.
    pub enabled: bool,
    /// Target stronger model reference (`provider/id` with optional `#variant`).
    pub model: Option<String>,
    /// Models explicitly approved for escalation in this project.
    pub approved_models: Vec<String>,
    /// Estimated cost of the stronger-model attempt in integer micro-units.
    pub estimated_cost_micros: u64,
}

/// Errors returned when parsing `projects.settings.escalation`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EscalationPolicyError {
    /// The `escalation` value was present but not an object.
    #[error("escalation settings must be an object")]
    InvalidType,
    /// One known field had an invalid type, length or range.
    #[error("invalid escalation field: {0}")]
    InvalidField(&'static str),
}

/// True when `value` is a credential-safe `provider/id` reference with an optional `#variant`
/// suffix. Matches the shared model-reference validator used by contracts/server boundaries: plain
/// provider/id syntax only, no URL userinfo, query strings, percent-encoding, secret-looking text
/// or control characters.
fn credential_safe_model_reference(value: &str) -> Option<&str> {
    if value.is_empty()
        || value.chars().count() > MAX_ESCALATION_MODEL_CHARS
        || value.chars().any(char::is_control)
        || value.contains(char::is_whitespace)
        || crate::knowledge::contains_secret(value)
        || value.contains("://")
        || value
            .bytes()
            .any(|byte| matches!(byte, b'@' | b'?' | b'&' | b'=' | b'%'))
    {
        return None;
    }
    let reference = match value.split_once('#') {
        Some((reference, variant)) => {
            if variant.is_empty()
                || variant.contains('#')
                || variant.chars().count() > 64
                || !variant.chars().all(|character| {
                    character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
                })
            {
                return None;
            }
            reference
        }
        None => value,
    };
    let (provider, id) = reference.split_once('/')?;
    if provider.is_empty()
        || provider == "."
        || provider == ".."
        || !provider
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return None;
    }
    let id_valid = id.split('/').all(|segment| {
        !segment.is_empty()
            && segment != "."
            && segment != ".."
            && segment.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b':')
            })
    });
    id_valid.then_some(value)
}

fn parse_optional_model(
    object: &serde_json::Map<String, Value>,
    field: &'static str,
) -> Result<Option<String>, EscalationPolicyError> {
    match object.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else if let Some(valid) = credential_safe_model_reference(trimmed) {
                Ok(Some(valid.to_owned()))
            } else {
                Err(EscalationPolicyError::InvalidField(field))
            }
        }
        Some(_) => Err(EscalationPolicyError::InvalidField(field)),
    }
}

impl EscalationPolicy {
    /// Parses the optional `escalation` object out of a project settings JSON value.
    ///
    /// A missing or `null` block yields the disabled default. Invalid field types are rejected so
    /// callers can fail closed (keep escalation disabled) without guessing configuration.
    ///
    /// # Errors
    ///
    /// Returns [`EscalationPolicyError`] when the block or one of its fields is malformed.
    pub fn from_settings(settings: &Value) -> Result<Self, EscalationPolicyError> {
        let Some(raw) = settings.get("escalation") else {
            return Ok(Self::default());
        };
        if raw.is_null() {
            return Ok(Self::default());
        }
        let object = raw.as_object().ok_or(EscalationPolicyError::InvalidType)?;
        let enabled = match object.get("enabled") {
            None => false,
            Some(Value::Bool(value)) => *value,
            Some(_) => return Err(EscalationPolicyError::InvalidField("enabled")),
        };
        let model = parse_optional_model(object, "model")?;
        let approved_models = match object.get("approved_models") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => {
                let mut models = Vec::with_capacity(items.len());
                for item in items {
                    let Some(text) = item.as_str() else {
                        return Err(EscalationPolicyError::InvalidField("approved_models"));
                    };
                    let trimmed = text.trim();
                    let Some(valid) = credential_safe_model_reference(trimmed) else {
                        return Err(EscalationPolicyError::InvalidField("approved_models"));
                    };
                    if !models.iter().any(|existing: &String| existing == valid) {
                        models.push(valid.to_owned());
                    }
                }
                models
            }
            Some(_) => return Err(EscalationPolicyError::InvalidField("approved_models")),
        };
        let estimated_cost_micros = match object.get("estimated_cost_micros") {
            None | Some(Value::Null) => 0,
            Some(value) => value
                .as_u64()
                .filter(|cost| *cost <= MAX_ESCALATION_COST_MICROS)
                .ok_or(EscalationPolicyError::InvalidField("estimated_cost_micros"))?,
        };
        Ok(Self {
            enabled,
            model,
            approved_models,
            estimated_cost_micros,
        })
    }

    /// True when the configured target model is present in the project's approved model list.
    #[must_use]
    pub fn target_model_approved(&self) -> bool {
        let Some(model) = normalized_model(self.model.as_deref()) else {
            return false;
        };
        self.approved_models
            .iter()
            .any(|approved| approved.trim() == model)
    }

    /// Returns the trimmed target model when configured and approved.
    #[must_use]
    pub fn approved_target_model(&self) -> Option<&str> {
        let model = normalized_model(self.model.as_deref())?;
        self.approved_models
            .iter()
            .any(|approved| approved.trim() == model)
            .then_some(model)
    }
}

fn normalized_model(value: Option<&str>) -> Option<&str> {
    credential_safe_model_reference(value?.trim())
}

fn is_generic_hypothesis(normalized: &str) -> bool {
    matches!(
        normalized,
        "failed"
            | "failure"
            | "error"
            | "generic failure"
            | "generic error"
            | "unknown error"
            | "unknown failure"
            | "unexpected error"
            | "unexpected failure"
            | "internal error"
            | "unspecified error"
            | "unspecified failure"
            | "task failed"
            | "run failed"
            | "agent failed"
            | "worker failed"
            | "opencode failed"
            | "command failed"
            | "verify failed"
            | "verification failed"
            | "test failed"
            | "tests failed"
            | "no output"
            | "no details"
            | "non-zero exit"
            | "non-zero exit code"
            | "verify command timed out"
            | "worktree left dirty after run"
            | "worktree was dirty at result time"
            | "reviewer rejected"
            | "run cancelled"
            | "cancelled"
            | "timeout"
    ) || normalized.starts_with("verify command failed with exit code")
        || normalized.starts_with("verify command exited with")
        || normalized.starts_with("verify failed with exit code")
        || normalized.starts_with("command failed with exit code")
        || normalized.starts_with("command exited with")
}

fn is_generic_hypothesis_text(normalized: &str) -> bool {
    is_generic_hypothesis(
        normalized
            .trim_matches(|character: char| matches!(character, '.' | ',' | ':' | ';' | '!' | '?')),
    )
}

fn strip_ansi_sequences(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if ('@'..='~').contains(&next) {
                    break;
                }
            }
        } else {
            output.push(ch);
        }
    }
    output
}

fn trim_token_punctuation(token: &str) -> &str {
    token.trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')' | '{' | '}' | ',' | ';' | ':'))
}

fn is_volatile_timestamp(token: &str) -> bool {
    let trimmed = trim_token_punctuation(token);
    if trimmed.chars().count() < 6 {
        return false;
    }
    let digits = trimmed.chars().filter(char::is_ascii_digit).count();
    digits >= 4
        && trimmed
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | 'T' | 'Z' | '.' | '+'))
        && (trimmed.contains(':') || trimmed.contains('-'))
}

fn is_hex_identifier(trimmed: &str) -> bool {
    trimmed.len() >= 12
        && trimmed.chars().all(|c| c.is_ascii_hexdigit())
        && trimmed.bytes().any(|b| b.is_ascii_digit())
}

fn is_hex_address(trimmed: &str) -> bool {
    trimmed
        .strip_prefix("0x")
        .is_some_and(|rest| rest.len() >= 4 && rest.chars().all(|c| c.is_ascii_hexdigit()))
}

fn is_uuid(token: &str) -> bool {
    let groups: Vec<&str> = token.split('-').collect();
    groups.len() == 5
        && groups.iter().map(|group| group.len()).eq([8, 4, 4, 4, 12])
        && groups
            .iter()
            .all(|group| group.chars().all(|c| c.is_ascii_hexdigit()))
}

const DURATION_SUFFIXES: [&str; 11] = [
    "milliseconds",
    "millisecond",
    "seconds",
    "second",
    "minutes",
    "minute",
    "secs",
    "sec",
    "min",
    "ms",
    "s",
];

fn is_duration_literal(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    for suffix in DURATION_SUFFIXES {
        if let Some(value) = lower.strip_suffix(suffix)
            && !value.is_empty()
            && value.chars().any(|c| c.is_ascii_digit())
            && value
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '.' | '_'))
        {
            return true;
        }
    }
    false
}

fn is_volatile_key(key: &str) -> bool {
    matches!(
        key.trim().to_ascii_lowercase().as_str(),
        "pid"
            | "attempt"
            | "run"
            | "build"
            | "job"
            | "worker"
            | "task"
            | "try"
            | "step"
            | "session"
            | "request"
            | "trace"
            | "span"
    )
}

fn is_identifier_like(value: &str) -> bool {
    let value = trim_token_punctuation(value);
    !value.is_empty()
        && value.chars().count() <= 64
        && value.bytes().any(|b| b.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '#'))
}

fn is_volatile_bracket_content(inside: &str) -> bool {
    let trimmed = inside.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.chars().all(|c| c.is_ascii_digit()) || is_volatile_timestamp(trimmed) {
        return true;
    }
    let token_end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    let first = trimmed[..token_end].trim_end_matches(':');
    if let Some((key, value)) = first.split_once('=')
        && is_volatile_key(key)
        && is_identifier_like(value)
    {
        return true;
    }
    if is_volatile_key(first) {
        let rest = trimmed[token_end..].trim_start();
        let value_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        return is_identifier_like(&rest[..value_end]);
    }
    false
}

fn strip_keyed_volatile_prefix(line: &str) -> Option<&str> {
    let token_end = line.find(char::is_whitespace).unwrap_or(line.len());
    let first = line[..token_end].trim_end_matches(':');
    if let Some((key, value)) = first.split_once('=')
        && is_volatile_key(key)
        && is_identifier_like(value)
    {
        return Some(&line[token_end..]);
    }
    if is_volatile_key(first) {
        let rest = line[token_end..].trim_start();
        let value_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let value = rest[..value_end].trim_end_matches(':');
        if is_identifier_like(value) {
            return Some(rest[value_end..].trim_start_matches(':').trim_start());
        }
    }
    None
}

fn strip_leading_volatile_prefix(line: &str) -> &str {
    let mut current = line.trim_start();
    loop {
        let next = if let Some(rest) = current.strip_prefix('[')
            && let Some((inside, after)) = rest.split_once(']')
            && is_volatile_bracket_content(inside)
        {
            after.trim_start()
        } else {
            let token_end = current.find(char::is_whitespace).unwrap_or(current.len());
            let token = &current[..token_end];
            if is_volatile_timestamp(token) {
                current[token_end..].trim_start()
            } else if let Some(after) = strip_keyed_volatile_prefix(current) {
                after.trim_start()
            } else {
                break;
            }
        };
        if next.len() == current.len() {
            break;
        }
        current = next;
    }
    current
}

const EXACT_PROGRESS_MARKERS: [&str; 16] = [
    "[stderr]",
    "[stdout]",
    "[truncated]",
    "\u{2026}[truncated]",
    "...[truncated]",
    "ok",
    "pass",
    "passed",
    "fail",
    "failed",
    "done",
    "success",
    "...",
    "\u{2026}",
    "failures:",
    "failures",
];

const PROGRESS_PREFIXES: [&str; 46] = [
    "compiling ",
    "checking ",
    "finished ",
    "running ",
    "doc-tests ",
    "downloading ",
    "downloaded ",
    "updating ",
    "locking ",
    "adding ",
    "fetching ",
    "fresh ",
    "documenting ",
    "executable ",
    "building ",
    "blocking waiting for file lock",
    "waiting for file lock",
    "collecting ",
    "installing ",
    "generating ",
    "starting ",
    "preparing ",
    "resolving ",
    "unpacking ",
    "extracting ",
    "linking ",
    "archiving ",
    "loading ",
    "waiting ",
    "npm notice",
    "npm warn",
    "added ",
    "removed ",
    "changed ",
    "audited ",
    "successfully installed ",
    "successfully built ",
    "requirement already satisfied",
    "using cached ",
    "collected ",
    "found ",
    "skipping ",
    "starting...",
    "error: could not compile",
    "error: test failed",
    "test result:",
];

/// Removes worker/redaction truncation markers anywhere in a line so a marker appended at a cut
/// point inside a test progress line cannot make the remaining fragment look like a diagnostic.
fn remove_truncation_markers(input: &str) -> String {
    let mut current = input.to_owned();
    loop {
        let before = current.len();
        for marker in TRUNCATION_MARKERS {
            current = current.replace(marker, "");
        }
        if current.len() == before {
            break;
        }
    }
    current
}

/// libtest emits this notice while a slow test is still executing (`test <name> has been running
/// for over 60 seconds`); the notice and any truncated prefix of it are progress, not a diagnostic.
const LONG_RUNNING_TEST_PREFIX: &str = "has been running for over";

/// True for cargo/libtest progress lines such as `test crate::suite::name ... ok`, including lines
/// cut by output bounds inside the test name (`test crate::suite::na`) or inside the status suffix
/// (`test crate::suite::name ... FAI`). The remainder after the test name must look like the
/// `... <status>` progress suffix so an ordinary diagnostic beginning with `test ` still qualifies
/// as a substantive failure hypothesis.
fn is_test_progress_line(lower: &str) -> bool {
    let Some(rest) = lower.strip_prefix("test ") else {
        return false;
    };
    let cleaned = remove_truncation_markers(rest);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return true;
    }
    let mut parts = trimmed.split_whitespace();
    let Some(_name) = parts.next() else {
        return true;
    };
    let remainder: Vec<&str> = parts.collect();
    if remainder.is_empty() {
        // A single test-path token without a status suffix is a test name cut off by truncation.
        return true;
    }
    // Treat the long-running notice and any truncated prefix of it as progress only.
    let joined_remainder = remainder.join(" ");
    if joined_remainder.starts_with(LONG_RUNNING_TEST_PREFIX)
        || joined_remainder.starts_with("has been running")
        || (!joined_remainder.is_empty()
            && LONG_RUNNING_TEST_PREFIX.starts_with(joined_remainder.as_str()))
    {
        return true;
    }
    let separator = remainder[0];
    if separator.is_empty() || separator.len() > 3 || !separator.chars().all(|c| c == '.') {
        return false;
    }
    let status_tokens = &remainder[1..];
    if status_tokens.is_empty() {
        // Truncated inside or right after the `...` separator.
        return true;
    }
    let status = status_tokens[0]
        .split([',', ':'])
        .next()
        .unwrap_or(status_tokens[0])
        .trim_matches(|c: char| matches!(c, '.' | ',' | ':' | ';'));
    if status.is_empty() {
        return separator.len() == 3;
    }
    let Some(known_status) = ["ok", "failed", "ignored", "bench"]
        .into_iter()
        .find(|known| known.starts_with(status))
    else {
        return false;
    };
    if status_tokens.len() == 1 {
        return true;
    }
    // `#[ignore = "reason"]` renders as `test <name> ... ignored, <reason>` (possibly cut off by
    // output truncation), so trailing reason text belongs to the progress line, not a diagnostic.
    known_status == "ignored"
}

/// True for libtest quiet-mode progress lines composed only of per-test result markers:
/// `.` for passed, `F` for failed, `i` for ignored and `b` for benchmark. The line carries no
/// failure diagnostic, so it must never become an escalation hypothesis by itself.
fn is_quiet_test_progress_line(lower: &str) -> bool {
    !lower.is_empty()
        && lower
            .chars()
            .all(|character| matches!(character, '.' | 'f' | 'i' | 'b'))
}

/// True for libtest failure-section separators such as `---- parser::tests::dotted_keys stdout ----`
/// (including lines cut inside the trailing suffix by output truncation). The header only names
/// the failing test; the substantive panic/assertion diagnostic follows on later lines.
fn is_failure_section_heading(line: &str) -> bool {
    line.trim_start().starts_with("---- ")
}

/// True for entries in libtest's trailing failure-name list (`failures:\n    path::test`). The
/// list repeats test names for failures already reported above or whose details were truncated;
/// a test name alone is not a failure hypothesis.
fn is_failure_name_list_line(raw_line: &str) -> bool {
    let cleaned = remove_truncation_markers(raw_line);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return false;
    }
    !trimmed.chars().any(char::is_whitespace)
        && trimmed.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | ':' | '.' | '-' | '/')
        })
}

fn is_progress_prefix_line(lower: &str) -> bool {
    PROGRESS_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
        || lower.starts_with("warning: build failed")
        || lower.starts_with("=== run")
        || lower.starts_with("--- pass")
        || lower.starts_with("--- fail")
        || lower.starts_with("--- skip")
        || is_test_progress_line(lower)
        || is_quiet_test_progress_line(lower)
        || (lower.starts_with('>') && lower.chars().count() > 1)
        || lower.chars().all(|c| {
            matches!(
                c,
                '.' | '*'
                    | '#'
                    | '-'
                    | '='
                    | '>'
                    | '<'
                    | '|'
                    | '/'
                    | '\\'
                    | ' '
                    | '['
                    | ']'
                    | '('
                    | ')'
                    | '%'
                    | '0'..='9'
            )
        })
}

fn is_progress_only_line(line: &str) -> bool {
    let lower = line.trim().to_ascii_lowercase();
    lower.is_empty()
        || EXACT_PROGRESS_MARKERS.contains(&lower.as_str())
        || is_progress_prefix_line(&lower)
}

fn normalize_volatile_token(token: &str) -> String {
    let core = trim_token_punctuation(token);
    if is_uuid(core) {
        return "<uuid>".to_owned();
    }
    if is_hex_address(core) {
        return "<address>".to_owned();
    }
    if is_hex_identifier(core) {
        return "<hash>".to_owned();
    }
    if is_duration_literal(core) {
        return "<duration>".to_owned();
    }
    if is_volatile_timestamp(core) {
        return "<timestamp>".to_owned();
    }
    token.to_ascii_lowercase()
}

/// True for the volatile numeric thread id emitted by modern Rust panic headers, for example
/// `thread 'main' (3593979) panicked at src/lib.rs:1:1:`. The surrounding thread name and panic
/// location stay meaningful; only the per-process id is ignored so repeated panics normalize to
/// the same hypothesis.
fn is_rust_panic_thread_id(tokens: &[&str], index: usize) -> bool {
    if index < 2 {
        return false;
    }
    let raw = tokens[index].trim_end_matches(':');
    let Some(inside) = raw
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return false;
    };
    if inside.is_empty() || !inside.chars().all(|character| character.is_ascii_digit()) {
        return false;
    }
    let previous = tokens[index - 1];
    previous.starts_with('\'')
        && previous.ends_with('\'')
        && previous.len() > 2
        && tokens[index - 2]
            .trim_end_matches(':')
            .eq_ignore_ascii_case("thread")
}

/// Truncation markers appended by worker output capture (`\n[truncated]`) and redaction bounds
/// (`…[truncated]`). They are presentation metadata, never failure diagnostics.
const TRUNCATION_MARKERS: [&str; 3] = ["\u{2026}[truncated]", "...[truncated]", "[truncated]"];

fn strip_trailing_truncation_marker(line: &str) -> &str {
    let mut current = line.trim_end();
    loop {
        let before = current;
        for marker in TRUNCATION_MARKERS {
            if let Some(prefix) = current.strip_suffix(marker) {
                current = prefix.trim_end();
            }
        }
        if current.len() == before.len() {
            break;
        }
    }
    current
}

fn normalize_hypothesis_line(line: &str) -> Option<String> {
    let line = strip_trailing_truncation_marker(line);
    let stripped = strip_leading_volatile_prefix(line);
    let trimmed = stripped.trim();
    if trimmed.is_empty() || is_progress_only_line(trimmed) {
        return None;
    }
    let raw_tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let tokens: Vec<String> = raw_tokens
        .iter()
        .enumerate()
        .filter(|(index, _)| !is_rust_panic_thread_id(&raw_tokens, *index))
        .map(|(_, token)| normalize_volatile_token(token))
        .filter(|token| !token.is_empty())
        .collect();
    let normalized = tokens.join(" ");
    // Reject each generic line individually so multiline generic output (for example
    // "failed\nno details" or "verify failed\nerror") cannot bypass the collapsed generic check
    // below by concatenating generic fragments into an unrecognized phrase.
    if normalized.is_empty() || is_generic_hypothesis_text(&normalized) {
        return None;
    }
    Some(normalized)
}

/// A non-zero exit can leave only headings, passing test names or counts in
/// the captured prefix. Spend the single transition only on a diagnostic.
/// Check the line shape before its words: a passing test may be named after
/// an exception or an assertion failure.
fn is_failure_diagnostic(line: &str) -> bool {
    let Some((first, _)) = line.split_once(' ') else {
        return false;
    };
    if let Some(detail) = line.strip_prefix("failed to ") {
        return detail.contains(' ') && !detail.starts_with("run tests");
    }
    if matches!(
        first.trim_end_matches('\u{fe0f}'),
        "✓" | "✔"
            | "√"
            | "ok"
            | "pass"
            | "passed"
            | "passed!"
            | "success"
            | "skip"
            | "tests:"
            | "suites:"
            | "fail"
            | "failed"
            | "failed!"
            | "❯"
            | "×"
            | "✗"
            | "ℹ"
            | "#"
            | "✘"
            | "✖"
            | "↓"
            | "↷"
            | "skip:"
            | "skipped"
            | "warn"
            | "warning:"
    ) || first
        .trim_matches(['(', ')', '[', ']', '.'])
        .parse::<usize>()
        .is_ok()
        || line.starts_with("not ok ")
        || line.starts_with("all checks ")
        || line.starts_with("test files ")
        || line.starts_with("test suites:")
        || line.starts_with("tests ")
        || line.starts_with("build ")
        || line.starts_with("===")
        || line.contains(" ... ok")
        || line.contains(" ... ignored")
        || line.contains(" ... failed")
        || line.contains(" passed [")
        || line.contains(" failed [")
    {
        return false;
    }

    // Domain-specific verification tools can report e.g. "parser failure"
    // or "failure while parsing ...". Mere mentions of a failure in a test
    // title, a counter or a successful check are not positive diagnostics.
    let failure = line.split_once("failure").is_some_and(|(prefix, detail)| {
        if !prefix.is_empty()
            && (!prefix.ends_with(' ')
                || prefix.split_whitespace().count() > 3
                || prefix.split_whitespace().any(|token| {
                    matches!(
                        token,
                        "no" | "without" | "expected" | "ignore" | "handles" | "reports"
                    )
                }))
        {
            return false;
        }
        if let Some(message) = detail.strip_prefix(": ") {
            return !message.starts_with("build failed")
                && !message.starts_with(|c: char| c.is_ascii_digit())
                && !is_generic_hypothesis_text(message);
        }
        (!prefix.is_empty() && (detail.is_empty() || detail.starts_with(' ')))
            || matches!(
                detail.split_whitespace().next(),
                Some("while" | "at" | "in" | "with" | "before" | "after")
            )
    });

    // Rust, TypeScript, .NET and common test runner diagnostics. Retain the
    // original location/description in the normalized signature.
    first.starts_with("error[")
        || first.ends_with("error:")
        || first.ends_with("exception:")
        || matches!(first, "panic:" | "assert" | "assertionerror" | "exception")
        || line.contains(" panicked at ")
        || line.contains(" panicked:")
        || line.contains(": error ")
        || line.contains(": error:")
        || line.contains("assertion failed")
        || line.contains("assertion `") && line.contains(" failed")
        || line.starts_with("e assert ")
        || line.starts_with("verify: failing ")
        || failure
}

/// Normalizes failure evidence into a candidate escalation hypothesis.
///
/// Returns `None` for blank, oversized or generic boilerplate evidence (for example an empty
/// verify output, a synthetic exit-code message or progress-only output with no failure
/// diagnostic). Leading volatile prefixes (timestamps, pids, attempts), progress lines and
/// ephemeral identifiers/durations are normalized away so the same repeated diagnostic cannot
/// consume the single escalation transition. Escalation hypothesis eligibility is kept separate
/// from the review feedback signature so a generic failure fingerprint can never trigger
/// escalation by itself.
#[must_use]
pub fn normalize_escalation_hypothesis(value: &str) -> Option<String> {
    let cleaned = strip_ansi_sequences(value);
    let mut normalized_lines = Vec::new();
    let mut in_failure_name_list = false;
    for raw_line in cleaned.lines() {
        let trimmed = strip_trailing_truncation_marker(raw_line).trim();
        if trimmed.is_empty() {
            // libtest separates some failure-name lists from surrounding sections with blank
            // lines; keep skipping a following test-name list until a non-list line appears.
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower == "failures:" || lower == "failures" {
            in_failure_name_list = true;
            continue;
        }
        if is_failure_section_heading(raw_line) {
            in_failure_name_list = false;
            continue;
        }
        if lower.starts_with("test result:") {
            in_failure_name_list = false;
            continue;
        }
        if in_failure_name_list {
            if is_failure_name_list_line(raw_line) {
                continue;
            }
            in_failure_name_list = false;
        }
        if let Some(line) = normalize_hypothesis_line(raw_line)
            && (is_failure_diagnostic(&line)
                || (!normalized_lines.is_empty()
                    && matches!(
                        line.split_whitespace().next(),
                        Some("note:" | "left:" | "right:" | "help:")
                    )))
        {
            normalized_lines.push(line);
        }
    }
    let collapsed = normalized_lines.join(" ");
    if collapsed.is_empty() {
        return None;
    }
    let bounded: String = collapsed
        .chars()
        .take(MAX_ESCALATION_HYPOTHESIS_CHARS)
        .collect();
    if is_generic_hypothesis_text(&bounded) {
        return None;
    }
    Some(bounded)
}

fn normalize_hypothesis(value: &str) -> Option<String> {
    normalize_escalation_hypothesis(value)
}

/// Deterministic inputs for one escalation decision.
#[derive(Debug, Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct EscalationInput<'a> {
    /// Shared failure classification of the failed attempt.
    pub failure_class: FailureClass,
    /// Candidate new hypothesis derived from the substantive failure evidence.
    pub hypothesis: Option<&'a str>,
    /// Previously recorded hypotheses/signatures for this task.
    pub previous_hypotheses: &'a [String],
    /// True when the existing attempt/review policy still allows a retry.
    pub retry_allowed: bool,
    /// True when the task already consumed its single escalation transition.
    pub already_escalated: bool,
    /// Effective implementation model of the failed attempt when known.
    pub current_model: Option<&'a str>,
    /// True when the approved model is currently available for execution.
    pub model_available: bool,
    /// True when worker/execution capacity is available for the next attempt.
    pub capacity_available: bool,
    /// Remaining budget across bounded scopes in micro-units; `None` means unlimited.
    pub remaining_budget_micros: Option<u64>,
}

/// Stable reason why escalation was skipped (persisted in events/audit for observability).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EscalationSkipReason {
    /// The project policy is disabled (the default).
    Disabled,
    /// The task already escalated once; at most one transition is allowed, including restarts.
    AlreadyEscalated,
    /// Attempt or review retry limits blocked another automatic attempt.
    RetryLimitExhausted,
    /// Only task-attributable failures escalate; infrastructure/configuration/review do not.
    NotSubstantiveFailure,
    /// No new failure hypothesis was supplied.
    HypothesisMissing,
    /// The failure hypothesis repeated a previously observed one.
    HypothesisRepeated,
    /// No approved target model is configured and available.
    ModelUnavailable,
    /// No execution capacity is currently available for the stronger model attempt.
    CapacityUnavailable,
    /// Remaining budget cannot cover the escalation's estimated cost.
    BudgetInsufficient,
}

impl EscalationSkipReason {
    /// Returns the stable `snake_case` wire/database label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::AlreadyEscalated => "already_escalated",
            Self::RetryLimitExhausted => "retry_limit_exhausted",
            Self::NotSubstantiveFailure => "not_substantive_failure",
            Self::HypothesisMissing => "hypothesis_missing",
            Self::HypothesisRepeated => "hypothesis_repeated",
            Self::ModelUnavailable => "model_unavailable",
            Self::CapacityUnavailable => "capacity_unavailable",
            Self::BudgetInsufficient => "budget_insufficient",
        }
    }
}

/// Accepted escalation plan recorded in the task escalation table and exposed on the run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscalationPlan {
    /// Stable reason label explaining why escalation occurred.
    pub reason: String,
    /// New hypothesis/signature justifying the escalation.
    pub hypothesis: String,
    /// Approved stronger model that the next attempt must use.
    pub model: String,
    /// Estimated cost of the escalated attempt in micro-units.
    pub estimated_cost_micros: u64,
}

/// Result of evaluating the optional escalation policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EscalationDecision {
    /// Escalate once to the plan's approved model.
    Escalate(EscalationPlan),
    /// Keep the normal model/retry policy unchanged and record why.
    Skip(EscalationSkipReason),
}

impl EscalationDecision {
    /// True when the decision is [`Self::Escalate`].
    #[must_use]
    pub const fn is_escalate(&self) -> bool {
        matches!(self, Self::Escalate(_))
    }

    /// Returns the skip reason when escalation did not occur.
    #[must_use]
    pub const fn skip_reason(&self) -> Option<EscalationSkipReason> {
        match self {
            Self::Escalate(_) => None,
            Self::Skip(reason) => Some(*reason),
        }
    }
}

/// Evaluates the optional escalation policy deterministically.
///
/// Ordering keeps safety invariants explicit:
/// 1. disabled default;
/// 2. one escalation per task (durable marker supplied by the caller);
/// 3. retry/review limits must still allow another attempt;
/// 4. only task-attributable (substantive) failures qualify;
/// 5. a non-empty, previously unseen hypothesis is required;
/// 6. the target model must be configured, approved, distinct from the current implementation
///    model and available;
/// 7. execution capacity must be available;
/// 8. a positive estimated cost must be configured (zero-cost estimates never bypass the budget
///    guard) and remaining budget must cover it.
#[must_use]
pub fn evaluate_escalation(
    policy: &EscalationPolicy,
    input: &EscalationInput<'_>,
) -> EscalationDecision {
    if !policy.enabled {
        return EscalationDecision::Skip(EscalationSkipReason::Disabled);
    }
    if input.already_escalated {
        return EscalationDecision::Skip(EscalationSkipReason::AlreadyEscalated);
    }
    if !input.retry_allowed {
        return EscalationDecision::Skip(EscalationSkipReason::RetryLimitExhausted);
    }
    if !matches!(input.failure_class, FailureClass::TaskAttributable) {
        return EscalationDecision::Skip(EscalationSkipReason::NotSubstantiveFailure);
    }
    let Some(hypothesis) = input.hypothesis.and_then(normalize_hypothesis) else {
        return EscalationDecision::Skip(EscalationSkipReason::HypothesisMissing);
    };
    let repeated = input.previous_hypotheses.iter().any(|previous| {
        normalize_hypothesis(previous).is_some_and(|normalized| normalized == hypothesis)
    });
    if repeated {
        return EscalationDecision::Skip(EscalationSkipReason::HypothesisRepeated);
    }
    let Some(model) = policy.approved_target_model() else {
        return EscalationDecision::Skip(EscalationSkipReason::ModelUnavailable);
    };
    if input
        .current_model
        .and_then(|current| normalized_model(Some(current)))
        .is_some_and(|current| current == model)
    {
        return EscalationDecision::Skip(EscalationSkipReason::ModelUnavailable);
    }
    if !input.model_available {
        return EscalationDecision::Skip(EscalationSkipReason::ModelUnavailable);
    }
    if !input.capacity_available {
        return EscalationDecision::Skip(EscalationSkipReason::CapacityUnavailable);
    }
    if policy.estimated_cost_micros == 0 {
        return EscalationDecision::Skip(EscalationSkipReason::BudgetInsufficient);
    }
    if let Some(remaining) = input.remaining_budget_micros
        && remaining < policy.estimated_cost_micros
    {
        return EscalationDecision::Skip(EscalationSkipReason::BudgetInsufficient);
    }
    EscalationDecision::Escalate(EscalationPlan {
        reason: ESCALATION_REASON_NEW_HYPOTHESIS.to_owned(),
        hypothesis,
        model: model.to_owned(),
        estimated_cost_micros: policy.estimated_cost_micros,
    })
}

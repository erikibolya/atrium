//! Dependency-free deterministic secret redaction for the desktop capture module.
//!
//! Mirrors the shared P1-08 / extension rules without extra crates: Atrium/provider token
//! prefixes, Bearer/Basic values, sensitive headers, PEM blocks, URL userinfo, sensitive query
//! parameters, key/value assignments and JWT-shaped tokens are replaced with `[REDACTED]`.
//! Applied before local draft persistence and before upload parts leave the desktop process.

use serde_json::{Map, Value};

/// Stable replacement marker.
pub const REDACTED: &str = "[REDACTED]";

const PREFIXED_TOKENS: &[(&str, usize)] = &[
    ("github_pat_", 8),
    ("atr_pat_", 1),
    ("atr_agt_", 1),
    ("atr_ses_", 1),
    ("atr_inv_", 1),
    ("atr_rst_", 1),
    ("sk_live_", 8),
    ("sk_test_", 8),
    ("rk_live_", 8),
    ("rk_test_", 8),
    ("glpat-", 8),
    ("xoxb-", 6),
    ("xoxp-", 6),
    ("xoxa-", 6),
    ("xoxr-", 6),
    ("ghp_", 4),
    ("gho_", 4),
    ("ghu_", 4),
    ("ghs_", 4),
    ("ghr_", 4),
    ("gha_", 4),
    ("npm_", 12),
    ("pypi-", 12),
    ("hf_", 12),
    ("sk-", 16),
];

const SENSITIVE_KEYS: &[&str] = &[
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

const QUERY_SENSITIVE_KEYS: &[&str] = &[
    "key",
    "code",
    "sig",
    "auth",
    "signature",
    "ticket",
    "policy",
];

const SENSITIVE_HEADERS: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "api-key",
    "x-auth-token",
    "x-csrf-token",
    "x-session-token",
    "x-access-token",
    "x-secret",
];

fn compact_key(key: &str) -> String {
    key.chars()
        .filter(|ch| !matches!(ch, '-' | '_' | '.' | ' '))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether an object key is sensitive (case/separator insensitive, suffix matching).
#[must_use]
pub fn is_sensitive_key(key: &str) -> bool {
    let normalized = key.to_lowercase();
    let compact = compact_key(key);
    SENSITIVE_KEYS.iter().any(|candidate| {
        let compact_candidate = compact_key(candidate);
        normalized == *candidate
            || compact == compact_candidate
            || compact.ends_with(&compact_candidate)
    })
}

fn is_query_sensitive_key(key: &str) -> bool {
    let normalized = key.to_lowercase();
    let compact = compact_key(key);
    is_sensitive_key(key)
        || QUERY_SENSITIVE_KEYS
            .iter()
            .any(|candidate| normalized == *candidate || compact == *candidate)
}

fn char_len_at(input: &str, index: usize) -> usize {
    input
        .get(index..)
        .and_then(|rest| rest.chars().next())
        .map_or(1, char::len_utf8)
}

fn is_word_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn is_token_body(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

fn redact_pem_blocks(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    loop {
        let Some(start) = rest.find("-----BEGIN ") else {
            output.push_str(rest);
            break;
        };
        let after_begin = &rest[start..];
        let Some(header_end_rel) = after_begin.find("PRIVATE KEY-----") else {
            output.push_str(rest);
            break;
        };
        let header_end = start + header_end_rel + "PRIVATE KEY-----".len();
        let Some(end_rel) = rest[header_end..].find("-----END ") else {
            output.push_str(&rest[..header_end]);
            output.push_str(REDACTED);
            break;
        };
        let end_start = header_end + end_rel;
        let Some(end_marker_rel) = rest[end_start..].find("PRIVATE KEY-----") else {
            output.push_str(rest);
            break;
        };
        let end = end_start + end_marker_rel + "PRIVATE KEY-----".len();
        output.push_str(&rest[..start]);
        output.push_str(REDACTED);
        rest = &rest[end..];
    }
    output
}

fn redact_header_lines(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for (index, line) in input.split_inclusive('\n').enumerate() {
        let _ = index;
        let (body, newline) = match line.strip_suffix("\r\n") {
            Some(body) => (body, "\r\n"),
            None => match line.strip_suffix('\n') {
                Some(body) => (body, "\n"),
                None => (line, ""),
            },
        };
        let trimmed = body.trim_start();
        let lower = trimmed.to_ascii_lowercase();
        let mut redacted = false;
        for header in SENSITIVE_HEADERS {
            if let Some(rest) = lower.strip_prefix(header) {
                if rest.trim_start().starts_with(':') {
                    let colon = body.find(':').unwrap_or(0);
                    output.push_str(&body[..=colon]);
                    output.push(' ');
                    output.push_str(REDACTED);
                    output.push_str(newline);
                    redacted = true;
                    break;
                }
            }
        }
        if !redacted {
            output.push_str(body);
            output.push_str(newline);
        }
    }
    output
}

fn redact_prefixed_tokens(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0;
    let mut last = 0;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if !byte.is_ascii() {
            cursor += char_len_at(input, cursor);
            continue;
        }
        let boundary = cursor == 0 || !is_word_char(bytes[cursor - 1]);
        if boundary {
            if let Some((prefix, min_body)) = PREFIXED_TOKENS
                .iter()
                .find(|(prefix, _)| bytes[cursor..].starts_with(prefix.as_bytes()))
            {
                let mut end = cursor + prefix.len();
                while end < bytes.len() && is_token_body(bytes[end]) {
                    end += 1;
                }
                if end - cursor - prefix.len() >= *min_body {
                    output.push_str(&input[last..cursor]);
                    output.push_str(REDACTED);
                    last = end;
                    cursor = end;
                    continue;
                }
            }
        }
        cursor += 1;
    }
    output.push_str(&input[last..]);
    output
}

fn redact_scheme_values(input: &str, schemes: &[&str]) -> String {
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0;
    let mut last = 0;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if !byte.is_ascii() {
            cursor += char_len_at(input, cursor);
            continue;
        }
        let boundary = cursor == 0 || !is_word_char(bytes[cursor - 1]);
        if boundary {
            let mut matched = None;
            for scheme in schemes {
                let len = scheme.len();
                if cursor + len <= bytes.len()
                    && bytes[cursor..cursor + len].eq_ignore_ascii_case(scheme.as_bytes())
                {
                    let after = cursor + len;
                    if after < bytes.len() && bytes[after].is_ascii_whitespace() {
                        let mut value_start = after;
                        while value_start < bytes.len()
                            && bytes[value_start].is_ascii_whitespace()
                            && bytes[value_start] != b'\n'
                            && bytes[value_start] != b'\r'
                        {
                            value_start += 1;
                        }
                        let mut value_end = value_start;
                        while value_end < bytes.len()
                            && !bytes[value_end].is_ascii_whitespace()
                            && !matches!(bytes[value_end], b',' | b';' | b'"' | b'\'')
                        {
                            value_end += 1;
                        }
                        if value_end - value_start >= 2 {
                            matched = Some((value_start, value_end));
                            break;
                        }
                    }
                }
            }
            if let Some((value_start, value_end)) = matched {
                output.push_str(&input[last..value_start]);
                output.push_str(REDACTED);
                last = value_end;
                cursor = value_end;
                continue;
            }
        }
        cursor += 1;
    }
    output.push_str(&input[last..]);
    output
}

fn redact_url_userinfo(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut last = 0;
    let mut cursor = 0;
    while cursor + 3 <= bytes.len() {
        if &bytes[cursor..cursor + 3] == b"://" {
            let authority_start = cursor + 3;
            let mut end = authority_start;
            while end < bytes.len()
                && !matches!(
                    bytes[end],
                    b'/' | b'?' | b'#' | b' ' | b'\t' | b'\n' | b'\r' | b'"' | b'\''
                )
            {
                end += 1;
            }
            if let Some(at_rel) = input[authority_start..end].find('@') {
                let at = authority_start + at_rel;
                output.push_str(&input[last..authority_start]);
                output.push_str(REDACTED);
                last = at;
                cursor = at + 1;
                continue;
            }
        }
        cursor += 1;
    }
    output.push_str(&input[last..]);
    output
}

fn redact_query_params(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0;
    let mut last = 0;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if !byte.is_ascii() {
            cursor += char_len_at(input, cursor);
            continue;
        }
        if byte == b'?' || byte == b'&' {
            let key_start = cursor + 1;
            let mut key_end = key_start;
            while key_end < bytes.len()
                && (bytes[key_end].is_ascii_alphanumeric()
                    || matches!(bytes[key_end], b'_' | b'.' | b'-'))
            {
                key_end += 1;
            }
            if key_end > key_start && key_end < bytes.len() && bytes[key_end] == b'=' {
                let key = &input[key_start..key_end];
                if is_query_sensitive_key(key) {
                    let value_start = key_end + 1;
                    let mut value_end = value_start;
                    while value_end < bytes.len()
                        && !matches!(
                            bytes[value_end],
                            b'&' | b'#' | b' ' | b'\t' | b'\n' | b'\r' | b'"' | b'\''
                        )
                    {
                        value_end += 1;
                    }
                    output.push_str(&input[last..value_start]);
                    output.push_str(REDACTED);
                    last = value_end;
                    cursor = value_end;
                    continue;
                }
            }
        }
        cursor += 1;
    }
    output.push_str(&input[last..]);
    output
}

fn redact_jwt(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut last = 0;
    let mut cursor = 0;
    while cursor + 3 <= bytes.len() {
        let boundary = cursor == 0 || !is_word_char(bytes[cursor - 1]);
        if boundary && &bytes[cursor..cursor + 3] == b"eyJ" {
            let mut end = cursor + 3;
            let mut dots = 0;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'_' | b'-' | b'.'))
            {
                if bytes[end] == b'.' {
                    dots += 1;
                }
                end += 1;
            }
            if dots >= 2 && end - cursor >= 20 {
                output.push_str(&input[last..cursor]);
                output.push_str(REDACTED);
                last = end;
                cursor = end;
                continue;
            }
        }
        cursor += 1;
    }
    output.push_str(&input[last..]);
    output
}

fn redact_assignments(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0;
    let mut last = 0;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if !byte.is_ascii() {
            cursor += char_len_at(input, cursor);
            continue;
        }
        let quote = if byte == b'"' || byte == b'\'' {
            Some(byte)
        } else {
            None
        };
        let key_start = cursor + usize::from(quote.is_some());
        if key_start >= bytes.len() {
            break;
        }
        let first = bytes[key_start];
        let key_can_start = first.is_ascii_alphabetic() || first == b'_';
        let boundary = cursor == 0 || quote.is_some() || !is_word_char(bytes[cursor - 1]);
        if key_can_start && boundary {
            let mut key_end = key_start;
            while key_end < bytes.len()
                && (bytes[key_end].is_ascii_alphanumeric()
                    || matches!(bytes[key_end], b'_' | b'-' | b'.'))
            {
                key_end += 1;
            }
            let mut after = key_end;
            if let Some(q) = quote {
                if after >= bytes.len() || bytes[after] != q {
                    cursor += 1;
                    continue;
                }
                after += 1;
            }
            let mut sep_index = after;
            while sep_index < bytes.len()
                && matches!(bytes[sep_index], b' ' | b'\t')
                && sep_index - after <= 4
            {
                sep_index += 1;
            }
            if sep_index < bytes.len()
                && matches!(bytes[sep_index], b':' | b'=')
                && key_end > key_start
            {
                let key = &input[key_start..key_end];
                if is_sensitive_key(key) {
                    let sep_end = sep_index + 1;
                    let mut value_start = sep_end;
                    while value_start < bytes.len() && matches!(bytes[value_start], b' ' | b'\t') {
                        value_start += 1;
                    }
                    if input[value_start..].starts_with(REDACTED) {
                        cursor = value_start + REDACTED.len();
                        continue;
                    }
                    let mut value_end = value_start;
                    if value_start < bytes.len() && matches!(bytes[value_start], b'"' | b'\'') {
                        let value_quote = bytes[value_start];
                        value_end = value_start + 1;
                        while value_end < bytes.len() && bytes[value_end] != value_quote {
                            if matches!(bytes[value_end], b'\n' | b'\r') {
                                break;
                            }
                            value_end += 1;
                        }
                        if value_end < bytes.len() && bytes[value_end] == value_quote {
                            value_end += 1;
                        }
                    } else {
                        while value_end < bytes.len()
                            && !bytes[value_end].is_ascii_whitespace()
                            && !matches!(bytes[value_end], b',' | b';' | b'&' | b'}' | b']')
                        {
                            value_end += 1;
                        }
                    }
                    output.push_str(&input[last..sep_end]);
                    output.push(' ');
                    output.push_str(REDACTED);
                    last = value_end;
                    cursor = value_end.max(sep_end);
                    continue;
                }
            }
        }
        cursor += 1;
    }
    output.push_str(&input[last..]);
    output
}

/// Redacts free-form text deterministically and idempotently.
#[must_use]
pub fn redact_text(input: &str) -> String {
    let step1 = redact_pem_blocks(input);
    let step2 = redact_header_lines(&step1);
    let step3 = redact_prefixed_tokens(&step2);
    let step4 = redact_scheme_values(&step3, &["Bearer", "Basic"]);
    let step5 = redact_url_userinfo(&step4);
    let step6 = redact_query_params(&step5);
    let step7 = redact_jwt(&step6);
    redact_assignments(&step7)
}

/// Recursively redacts JSON values: sensitive keys and all string values are scrubbed.
#[must_use]
pub fn redact_json_value(value: &Value) -> Value {
    redact_json_inner(value, 0)
}

fn redact_json_inner(value: &Value, depth: usize) -> Value {
    if depth > 64 {
        return Value::String(REDACTED.to_string());
    }
    match value {
        Value::String(text) => Value::String(redact_text(text)),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| redact_json_inner(item, depth + 1))
                .collect(),
        ),
        Value::Object(object) => {
            let mut out = Map::with_capacity(object.len());
            for (key, item) in object {
                if is_sensitive_key(key) && !item.is_null() {
                    out.insert(key.clone(), Value::String(REDACTED.to_string()));
                } else {
                    out.insert(key.clone(), redact_json_inner(item, depth + 1));
                }
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

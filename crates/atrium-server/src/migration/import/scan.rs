use super::{ApiResult, Value, check, invalid};
use crate::artifacts::storage::{ArtifactConfig, detect_upload_mime, validate_media_constraints};
use atrium_core::redaction::{is_sensitive_field_name, redact_text};
use serde_json::json;

// The converter uses a more specific marker for database URIs. Compare
// against the P1 redactor with just that spelling normalized for inspection.
fn safe(s: &str) -> ApiResult<()> {
    let normalized = s.replace("[REDACTED_DATABASE_URL]", "[REDACTED]");
    check(redact_text(&normalized) == normalized)?;
    let lower = s.to_ascii_lowercase();
    check(
        ![
            "-----begin ",
            "atr_pat_",
            "atr_agt_",
            "rl_pat_",
            "rl_agt_",
            "rl_inv_",
            "rl_rst_",
            "github_pat_",
            "ghp_",
            "gho_",
            "ghu_",
            "ghs_",
            "ghr_",
            "$argon2",
            "$2a$",
            "$2b$",
            "$2y$",
            "postgres://",
            "postgresql://",
            "redis://",
            "mysql://",
            "mongodb://",
            "mongodb+srv://",
            "file://",
            "/home/",
            "/mnt/",
            "/users/",
            "/root/",
            "/var/",
            "/etc/",
            "/opt/",
            "/srv/",
            "/tmp/",
            "\\\\",
        ]
        .iter()
        .any(|needle| lower.contains(needle)),
    )?;
    for token in lower.split(|c: char| c.is_whitespace() || "\"'&;?,#(".contains(c)) {
        if token
            .as_bytes()
            .get(1..3)
            .is_some_and(|s| s == b":\\" || s == b":/")
        {
            return Err(invalid());
        }
        if let Some((key, value)) = token.split_once('=')
            && matches!(
                key,
                "auth"
                    | "key"
                    | "sig"
                    | "signature"
                    | "token"
                    | "access_token"
                    | "refresh_token"
                    | "password"
                    | "pwd"
                    | "secret"
                    | "apikey"
                    | "api_key"
                    | "authorization"
            )
            && value != "[redacted]"
        {
            return Err(invalid());
        }
    }
    Ok(())
}

fn walk(v: &Value, depth: usize, free: bool) -> ApiResult<()> {
    check(depth <= 32)?;
    match v {
        Value::Array(a) => {
            for item in a {
                walk(item, depth + 1, free)?;
            }
        }
        Value::Object(o) => {
            for (k, x) in o {
                safe(k)?;
                if free {
                    let normalized: String = k
                        .to_ascii_lowercase()
                        .chars()
                        .filter(char::is_ascii_alphanumeric)
                        .collect();
                    check(
                        !is_sensitive_field_name(k)
                            && !normalized.ends_with("token")
                            && ![
                                "password",
                                "passwd",
                                "secret",
                                "privatekey",
                                "apikey",
                                "tokenhash",
                                "securitystamp",
                                "connectionstring",
                                "databaseurl",
                                "authorization",
                                "cookie",
                                "credential",
                                "bearer",
                                "signingkey",
                                "encryptionkey",
                                "passphrase",
                                "tokenfile",
                            ]
                            .iter()
                            .any(|part| normalized.contains(part)),
                    )?;
                }
                walk(x, depth + 1, free)?;
            }
        }
        Value::String(s) => safe(s)?,
        _ => {}
    }
    Ok(())
}

pub(super) fn unstructured(v: &Value) -> ApiResult<()> {
    walk(v, 0, true)
}

// Limit allocation amplification from dense, deeply nested arrays before
// materializing any serde_json tree. Valid converter bundles are pretty printed.
fn structure_limit(bytes: &[u8]) -> ApiResult<()> {
    let mut budget = 500_000;
    let (mut depth, mut quoted, mut escape) = (0, false, false);
    for &b in bytes {
        if escape {
            escape = false;
        } else if b == b'\\' {
            escape = true;
        } else if b == b'"' {
            quoted = !quoted;
        } else if !quoted {
            match b {
                b'{' | b'[' => {
                    depth += 1;
                    budget -= 1;
                }
                b'}' | b']' => depth -= 1,
                b',' | b':' => budget -= 1,
                _ => {}
            }
            check(budget >= 0 && (0..=32).contains(&depth))?;
        }
    }
    check(depth == 0 && !quoted)
}

// JSON artifacts retain their input key order. Count separators outside
// strings in the already parsed JSON: serde's map can only lose members
// (including escaped aliases) on duplicate keys, never introduce new ones.
fn members(v: &Value) -> usize {
    match v {
        Value::Array(a) => a.iter().map(members).sum(),
        Value::Object(o) => o.len() + o.values().map(members).sum::<usize>(),
        _ => 0,
    }
}

fn unique_keys(bytes: &[u8], v: &Value) -> ApiResult<()> {
    let (mut quoted, mut escape, mut count) = (false, false, 0);
    for &b in bytes {
        if escape {
            escape = false;
        } else if b == b'\\' {
            escape = true;
        } else if b == b'"' {
            quoted = !quoted;
        } else if !quoted && b == b':' {
            count += 1;
        }
    }
    check(count == members(v))
}

pub(super) fn canonical(bytes: &[u8]) -> ApiResult<Value> {
    structure_limit(bytes)?;
    let v: Value = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    walk(&v, 0, false)?;
    // Restrict v1 to the intersection of JS and serde canonical encodings.
    // In particular reject duplicate keys, alternate escapes and trailing data.
    let mut encoded = serde_json::to_vec_pretty(&v).map_err(|_| invalid())?;
    encoded.push(b'\n');
    check(encoded == bytes)?;
    Ok(v)
}

pub(super) fn inspect(config: &ArtifactConfig, bytes: &[u8], mime: &str) -> ApiResult<Value> {
    check((bytes.len() as u64) <= config.effective_max_bytes(mime))?;
    if matches!(
        bytes.iter().find(|b| !b.is_ascii_whitespace()),
        Some(b'{' | b'[')
    ) {
        // The P4 sniffer also tries JSON detection for text.
        check(bytes.len() <= 5 * 1024 * 1024)?;
        if mime == "application/json" {
            structure_limit(bytes)?;
        }
    }
    check(detect_upload_mime(bytes) == Some(mime))?;
    let media = validate_media_constraints(mime, bytes, bytes.len() as u64, config)
        .map_err(|_| invalid())?;
    match mime {
        "application/json" => {
            let value: Value = serde_json::from_slice(bytes).map_err(|_| invalid())?;
            unstructured(&value)?;
            unique_keys(bytes, &value)?;
            safe(std::str::from_utf8(bytes).map_err(|_| invalid())?)?;
        }
        "text/plain" => safe(std::str::from_utf8(bytes).map_err(|_| invalid())?)?,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "video/mp4" | "video/webm" => {
            // Inspect embedded printable metadata without treating compressed
            // data as UTF-8. Reject credentials even in a valid image header.
            for part in bytes
                .split(|b| !b.is_ascii_graphic() && *b != b' ')
                .filter(|s| s.len() >= 6)
            {
                safe(std::str::from_utf8(part).map_err(|_| invalid())?)?;
            }
        }
        _ => return Err(invalid()),
    }
    Ok(
        json!({"metadata":media.to_metadata_value(),"scanned":matches!(mime,"application/json"|"text/plain")}),
    )
}

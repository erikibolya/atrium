//! Redaction and bounded text helpers for the `OpenCode` adapter.

use atrium_core::redaction::{RedactionConfig, TRUNCATION_SUFFIX};
use std::sync::{Arc, RwLock};

/// Deterministic redaction plus UTF-8-safe byte caps for adapter diagnostics and events.
#[derive(Clone)]
pub(crate) struct Redactor {
    config: Arc<RwLock<RedactionConfig>>,
}

impl Redactor {
    /// Builds a redactor with core pattern redaction and additional known secrets.
    pub(crate) fn new(known_secrets: &[String]) -> Self {
        let mut config = RedactionConfig::new();
        for secret in known_secrets {
            if !secret.is_empty() {
                config = config.with_known_secret(secret.clone());
            }
        }
        Self {
            config: Arc::new(RwLock::new(config)),
        }
    }

    pub(crate) fn protect(&self, value: &super::SecretValue) {
        let mut config = self
            .config
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *config = config
            .clone()
            .with_known_secret(value.expose_secret().to_owned());
    }

    /// Redacts free-form text using core patterns and known secrets.
    pub(crate) fn text(&self, input: &str) -> String {
        self.config
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .redact_text(input)
    }

    /// Redacts `input` and caps it to at most `max_bytes` UTF-8 bytes with a truncation marker.
    pub(crate) fn bounded(&self, input: &str, max_bytes: usize) -> String {
        cap_utf8(&self.text(input), max_bytes)
    }
}

/// Caps `text` to at most `max_bytes` UTF-8 bytes.
///
/// When truncation occurs and `TRUNCATION_SUFFIX` fits, the suffix is appended inside the cap.
pub(crate) fn cap_utf8(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    if max_bytes == 0 {
        return String::new();
    }
    let marker = TRUNCATION_SUFFIX;
    if max_bytes <= marker.len() {
        let end = floor_char_boundary(text, max_bytes);
        return text[..end].to_owned();
    }
    let keep = floor_char_boundary(text, max_bytes - marker.len());
    let mut out = String::with_capacity(keep + marker.len());
    out.push_str(&text[..keep]);
    out.push_str(marker);
    out
}

pub(crate) fn floor_char_boundary(text: &str, mut index: usize) -> usize {
    index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

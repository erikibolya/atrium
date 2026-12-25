//! Diagnostics redaction and host-path scrubbing for renderer logs/errors/stderr.

use std::path::Path;

use atrium_core::redaction::{RedactionConfig, bound_text};

/// Redacts known secrets/patterns and configured host paths from adapter diagnostics.
#[derive(Debug, Clone)]
pub struct DiagnosticsRedactor {
    config: RedactionConfig,
    host_paths: Vec<String>,
    max_chars: usize,
}

impl DiagnosticsRedactor {
    /// Creates a redactor with known secret values and host paths that must never be echoed.
    #[must_use]
    pub fn new(
        known_secrets: impl IntoIterator<Item = String>,
        host_paths: impl IntoIterator<Item = String>,
        max_chars: usize,
    ) -> Self {
        let mut config = RedactionConfig::default().with_max_chars(max_chars);
        for secret in known_secrets {
            config = config.with_known_secret(secret);
        }
        let mut paths: Vec<String> = host_paths
            .into_iter()
            .filter(|path| path.len() > 1)
            .collect();
        paths.sort_by(|left, right| right.len().cmp(&left.len()).then_with(|| left.cmp(right)));
        paths.dedup();
        Self {
            config,
            host_paths: paths,
            max_chars,
        }
    }

    /// Adds a path that must be scrubbed from diagnostics.
    pub fn add_host_path(&mut self, path: &Path) {
        let raw = path.to_string_lossy().into_owned();
        if raw.len() > 1 {
            self.host_paths.push(raw);
            self.host_paths
                .sort_by(|left, right| right.len().cmp(&left.len()).then_with(|| left.cmp(right)));
            self.host_paths.dedup();
        }
    }

    /// Redacts and bounds text; host paths are replaced with `[WORKDIR]`.
    #[must_use]
    pub fn redact(&self, input: &str, max_chars: Option<usize>) -> String {
        let mut text = self.config.redact_text(input);
        for path in &self.host_paths {
            if text.contains(path) {
                text = text.replace(path, "[WORKDIR]");
            }
        }
        bound_text(&text, max_chars.unwrap_or(self.max_chars))
    }

    /// Recursively redacts JSON string values and scrubs host paths in them.
    #[must_use]
    pub fn redact_json(&self, value: &serde_json::Value) -> serde_json::Value {
        let redacted = self.config.redact_json_value(value);
        match redacted {
            serde_json::Value::String(text) => {
                let mut scrubbed = text;
                for path in &self.host_paths {
                    if scrubbed.contains(path) {
                        scrubbed = scrubbed.replace(path, "[WORKDIR]");
                    }
                }
                serde_json::Value::String(bound_text(&scrubbed, self.max_chars))
            }
            serde_json::Value::Array(items) => {
                serde_json::Value::Array(items.iter().map(|item| self.redact_json(item)).collect())
            }
            serde_json::Value::Object(map) => {
                let mut output = serde_json::Map::new();
                for (key, item) in map {
                    let safe_key = self.redact(&key, Some(128));
                    output.insert(safe_key, self.redact_json(&item));
                }
                serde_json::Value::Object(output)
            }
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_secrets_and_host_paths() {
        let redactor = DiagnosticsRedactor::new(
            vec!["TEST_RendererSecret_123".to_owned()],
            vec![
                "/home/eriki/private/workspace".to_owned(),
                "C:\\Users\\eriki\\secret".to_owned(),
            ],
            400,
        );
        let output = redactor.redact(
            "leak TEST_RendererSecret_123 at /home/eriki/private/workspace/file and C:\\Users\\eriki\\secret\\x token=abc",
            None,
        );
        assert!(!output.contains("TEST_RendererSecret_123"));
        assert!(!output.contains("/home/eriki/private/workspace"));
        assert!(!output.contains("C:\\Users\\eriki\\secret"));
        assert!(output.contains("[REDACTED]"));
        assert!(output.contains("[WORKDIR]"));
        assert!(
            !redactor
                .redact(&"x".repeat(1000), Some(50))
                .contains(&"x".repeat(51))
        );
    }
}

//! Native text-provider adapter for text-only server features.
//!
//! Disabled by default: when `ATRIUM_AI_PROVIDER` is unset/`disabled`, no network client is built
//! and role drafting keeps the deterministic template while remediation chat reports an honest
//! unavailable state. When set to `openai_compatible`, the adapter calls
//! `POST {ATRIUM_AI_BASE_URL}/chat/completions` with the configured model and optional bearer key.
//!
//! Secrets never appear in `Debug` output, error messages, logs, prompts or responses. The adapter
//! is bounded: fixed timeout, fixed output token cap, bounded response bytes and bounded text.

use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};

/// Environment variable selecting the native provider mode (`disabled` or `openai_compatible`).
pub const AI_PROVIDER_ENV: &str = "ATRIUM_AI_PROVIDER";
/// Environment variable holding the OpenAI-compatible base URL.
pub const AI_BASE_URL_ENV: &str = "ATRIUM_AI_BASE_URL";
/// Environment variable holding the provider model id.
pub const AI_MODEL_ENV: &str = "ATRIUM_AI_MODEL";
/// Environment variable holding the optional provider bearer key.
pub const AI_API_KEY_ENV: &str = "ATRIUM_AI_API_KEY";
/// Environment variable holding the provider timeout in milliseconds.
pub const AI_TIMEOUT_MS_ENV: &str = "ATRIUM_AI_TIMEOUT_MS";

/// Default provider request timeout in milliseconds.
pub const DEFAULT_AI_TIMEOUT_MS: u64 = 30_000;
/// Lowest accepted provider request timeout in milliseconds.
pub const MIN_AI_TIMEOUT_MS: u64 = 1_000;
/// Highest accepted provider request timeout in milliseconds.
pub const MAX_AI_TIMEOUT_MS: u64 = 120_000;
/// Maximum provider response bytes accepted before JSON parsing.
pub const MAX_AI_RESPONSE_BYTES: usize = 128 * 1024;
/// Maximum provider response text characters returned to callers.
pub const MAX_AI_RESPONSE_CHARS: usize = 32_768;

/// Supported native provider modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderMode {
    /// No native provider; server features keep deterministic/disabled behaviour.
    Disabled,
    /// OpenAI-compatible `chat/completions` HTTP endpoint.
    OpenAiCompatible,
}

impl ProviderMode {
    /// Parses the configured mode value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "disabled" | "off" => Some(Self::Disabled),
            "openai_compatible" | "openai-compatible" => Some(Self::OpenAiCompatible),
            _ => None,
        }
    }

    /// Stable configuration label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::OpenAiCompatible => "openai_compatible",
        }
    }
}

/// Validated native provider configuration (secret redacted in `Debug`).
#[derive(Clone)]
pub struct ProviderConfig {
    mode: ProviderMode,
    base_url: Option<String>,
    model: Option<String>,
    api_key: Option<String>,
    timeout: Duration,
}

impl fmt::Debug for ProviderConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProviderConfig")
            .field("mode", &self.mode)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &self.api_key.as_ref().map(|_| "[REDACTED]"))
            .field("timeout_ms", &self.timeout.as_millis())
            .finish()
    }
}

impl ProviderConfig {
    /// Creates a validated provider configuration.
    #[must_use]
    pub fn new(
        mode: ProviderMode,
        base_url: Option<String>,
        model: Option<String>,
        api_key: Option<String>,
        timeout_ms: u64,
    ) -> Self {
        Self {
            mode,
            base_url,
            model,
            api_key,
            timeout: Duration::from_millis(timeout_ms),
        }
    }

    /// Disabled default used by tests and deployments without provider configuration.
    #[must_use]
    pub fn disabled() -> Self {
        Self::new(
            ProviderMode::Disabled,
            None,
            None,
            None,
            DEFAULT_AI_TIMEOUT_MS,
        )
    }

    /// True when the native provider is enabled.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        matches!(self.mode, ProviderMode::OpenAiCompatible)
    }

    /// Configured mode.
    #[must_use]
    pub const fn mode(&self) -> ProviderMode {
        self.mode
    }

    /// Configured base URL (never contains credentials).
    #[must_use]
    pub fn base_url(&self) -> Option<&str> {
        self.base_url.as_deref()
    }

    /// Configured model id.
    #[must_use]
    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    /// Request timeout.
    #[must_use]
    pub const fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Chat-completions endpoint URL.
    #[must_use]
    pub fn chat_completions_url(&self) -> Option<String> {
        self.base_url
            .as_deref()
            .map(|base| format!("{}/chat/completions", base.trim_end_matches('/')))
    }
}

/// Provider failure with a fixed, secret-free message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    /// Provider mode is disabled.
    #[error("AI provider is not configured.")]
    Disabled,
    /// Request timed out.
    #[error("AI provider timed out.")]
    Timeout,
    /// Transport/connect error.
    #[error("AI provider is unreachable.")]
    Transport,
    /// Non-success HTTP status.
    #[error("AI provider returned HTTP {0}.")]
    HttpStatus(u16),
    /// Missing or malformed response payload.
    #[error("AI provider returned an invalid response.")]
    InvalidResponse,
    /// Response exceeded the byte/text cap.
    #[error("AI provider response exceeded the size limit.")]
    TooLarge,
}

impl ProviderError {
    /// Stable machine-readable failure code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Disabled => "ai_provider_disabled",
            Self::Timeout => "ai_provider_timeout",
            Self::Transport => "ai_provider_unreachable",
            Self::HttpStatus(_) => "ai_provider_error",
            Self::InvalidResponse => "ai_provider_invalid_response",
            Self::TooLarge => "ai_provider_response_too_large",
        }
    }

    /// Safe fixed English message for API responses (never includes provider body or secrets).
    #[must_use]
    pub fn safe_message(&self) -> String {
        match self {
            Self::Disabled => "AI provider is not configured.".to_owned(),
            Self::Timeout => "AI provider timed out.".to_owned(),
            Self::Transport => "AI provider is unreachable.".to_owned(),
            Self::HttpStatus(_) => "AI provider returned an error.".to_owned(),
            Self::InvalidResponse => "AI provider returned an invalid response.".to_owned(),
            Self::TooLarge => "AI provider response exceeded the size limit.".to_owned(),
        }
    }
}

/// Narrow text generation seam.
#[async_trait]
pub trait NativeTextProvider: Send + Sync {
    /// Generates one bounded text response for a system/user prompt pair.
    async fn generate(&self, system: &str, user: &str) -> Result<String, ProviderError>;
}

/// OpenAI-compatible HTTP chat-completions adapter.
pub struct OpenAiCompatibleProvider {
    client: reqwest::Client,
    endpoint: String,
    model: String,
    api_key: Option<String>,
}

impl fmt::Debug for OpenAiCompatibleProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OpenAiCompatibleProvider")
            .field("endpoint", &self.endpoint)
            .field("model", &self.model)
            .field("has_api_key", &self.api_key.is_some())
            .finish_non_exhaustive()
    }
}

impl OpenAiCompatibleProvider {
    /// Builds the adapter when provider mode is enabled; `None` when disabled.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::InvalidResponse`] when enabled configuration is incomplete or the
    /// HTTP client cannot be constructed.
    pub fn from_config(config: &ProviderConfig) -> Result<Option<Self>, ProviderError> {
        if !config.is_enabled() {
            return Ok(None);
        }
        let endpoint = config
            .chat_completions_url()
            .ok_or(ProviderError::InvalidResponse)?;
        let model = config
            .model()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or(ProviderError::InvalidResponse)?
            .to_owned();
        let client = reqwest::Client::builder()
            .timeout(config.timeout())
            .build()
            .map_err(|_| ProviderError::Transport)?;
        Ok(Some(Self {
            client,
            endpoint,
            model,
            api_key: config.api_key.clone(),
        }))
    }
}

#[async_trait]
impl NativeTextProvider for OpenAiCompatibleProvider {
    async fn generate(&self, system: &str, user: &str) -> Result<String, ProviderError> {
        let body = json!({
            "model": self.model,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user }
            ],
            "temperature": 0.2,
            "max_tokens": 1200
        });
        let mut request = self.client.post(&self.endpoint).json(&body);
        if let Some(key) = &self.api_key {
            request = request.bearer_auth(key);
        }
        let response = request.send().await.map_err(|error| {
            if error.is_timeout() {
                ProviderError::Timeout
            } else {
                ProviderError::Transport
            }
        })?;
        let status = response.status();
        if !status.is_success() {
            return Err(ProviderError::HttpStatus(status.as_u16()));
        }
        let bytes = read_bounded_body(response).await?;
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|_| ProviderError::InvalidResponse)?;
        let content = value
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
            .and_then(|choice| choice.get("message"))
            .and_then(|message| message.get("content"))
            .and_then(Value::as_str)
            .ok_or(ProviderError::InvalidResponse)?
            .trim();
        if content.is_empty() {
            return Err(ProviderError::InvalidResponse);
        }
        if content.chars().count() > MAX_AI_RESPONSE_CHARS {
            return Err(ProviderError::TooLarge);
        }
        Ok(content.to_owned())
    }
}

async fn read_bounded_body(mut response: reqwest::Response) -> Result<Vec<u8>, ProviderError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        if error.is_timeout() {
            ProviderError::Timeout
        } else {
            ProviderError::Transport
        }
    })? {
        if bytes.len().saturating_add(chunk.len()) > MAX_AI_RESPONSE_BYTES {
            return Err(ProviderError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Builds the provider for a configuration, returning `Ok(None)` when disabled.
///
/// # Errors
///
/// Returns [`ProviderError`] when enabled configuration is incomplete.
pub fn build_provider(
    config: &ProviderConfig,
) -> Result<Option<Box<dyn NativeTextProvider>>, ProviderError> {
    Ok(OpenAiCompatibleProvider::from_config(config)?
        .map(|provider| Box::new(provider) as Box<dyn NativeTextProvider>))
}

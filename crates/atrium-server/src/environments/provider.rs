#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::collapsible_if,
    clippy::unnecessary_lazy_evaluations,
    clippy::doc_markdown,
    clippy::similar_names,
    clippy::too_many_arguments,
    clippy::struct_field_names
)]

//! Isolated deployment provider adapters (AT-S16).
//!
//! The server never performs live deployments in tests and never persists secrets. Provider
//! configuration stores only non-secret fields plus optional `secret_ref` pointers. Adapters
//! produce deterministic dispatch descriptors and parse provider/CI status into typed reports;
//! a deployment is only marked `succeeded` by the service when the report confirms the exact
//! commit sha and (when supplied) version/tag.
//!
//! Operational adapters:
//!
//! - [`GiteaActionsProvider`] — Gitea Actions `workflow_dispatch` dispatcher with HMAC-SHA256
//!   request signing, real HTTP dispatch/status/cancel through [`ProviderHttpTransport`] and
//!   exact commit/tag/image-tag status confirmation.
//! - [`GenericWebhookProvider`] — signed JSON webhook dispatcher with a CI status URL poll and
//!   signed cancellation request.
//!
//! Test-only adapters are isolated behind an explicit test registry:
//!
//! - [`FakeProvider`] — deterministic test/local adapter configured by `provider_config.fake_outcome`;
//!   never enabled in [`EnvironmentProviderRegistry::default`].
//! - [`WatchtowerAlphaFixture`] — ORCHID-like alpha fixture modelling an image-tag based
//!   Watchtower-style rollout where only the exact image tag for a commit becomes live.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use atrium_core::environments::{
    CandidateCompositionReport, CandidateCompositionRequest, CandidateCompositionStatus,
    DeploymentSourceType, EnvironmentKind, candidate_composition_request_digest,
    is_allowed_secret_reference, is_full_commit_sha, is_protected_branch, looks_like_raw_secret,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use url::Url;

pub(crate) mod push;

/// Boxed future returned by async provider adapters.
pub type ProviderFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, ProviderError>> + Send + 'a>>;

/// Error returned by a provider adapter (never embeds secrets or raw headers).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    /// Provider configuration is missing/invalid for this adapter.
    #[error("provider configuration is invalid: {0}")]
    InvalidConfig(&'static str),
    /// Provider rejected the dispatch/request.
    #[error("provider rejected the request: {0}")]
    Rejected(String),
    /// Provider transport/status failure.
    #[error("provider status is unavailable")]
    Unavailable,
}

impl ProviderError {
    /// Returns true when a status observation failed transiently (transport/network outage,
    /// request timeout, rate limiting or a provider `5xx`) and must not be interpreted as a
    /// confirmed terminal provider outcome.
    #[must_use]
    pub fn is_transient_observation_failure(&self) -> bool {
        match self {
            Self::Unavailable => true,
            Self::Rejected(code) => {
                code == "http_status_408"
                    || code == "http_status_429"
                    || code
                        .strip_prefix("http_status_")
                        .and_then(|status| status.parse::<u16>().ok())
                        .is_some_and(|status| (500..600).contains(&status))
            }
            Self::InvalidConfig(_) => false,
        }
    }

    /// Stable non-secret code describing a transient status-observation failure.
    #[must_use]
    pub fn transient_observation_code(&self) -> String {
        match self {
            Self::Unavailable => "provider_unavailable".to_owned(),
            Self::Rejected(code) if self.is_transient_observation_failure() => code.clone(),
            Self::Rejected(_) | Self::InvalidConfig(_) => "provider_observation_failed".to_owned(),
        }
    }
}

/// Fails closed on a non-2xx provider HTTP response returned through an injected transport.
///
/// The operational reqwest transport already converts non-2xx responses into
/// `ProviderError::Rejected("http_status_<code>")`; adapters enforce the same contract for any
/// transport (for example an isolated test/CI fixture) so `408`/`429`/`5xx` status observations
/// are classified as transient instead of being parsed as an empty pending body.
fn ensure_provider_http_success(status: u16) -> Result<(), ProviderError> {
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(ProviderError::Rejected(format!("http_status_{status}")))
    }
}

/// Maximum bounded poll attempts while waiting for an asynchronous candidate compose workflow.
const GITEA_COMPOSE_MAX_POLLS: u32 = 600;

/// Server-verified candidate facts carried to provider adapters.
///
/// Provider adapters fail closed and never dispatch a candidate deployment unless the server
/// verified all selected tasks and proved the selection is contiguous in merge history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderCandidateFacts {
    /// All selected tasks passed server-verified verification and review evidence.
    pub verified: bool,
    /// Selected tasks form a contiguous block in persisted merge history.
    pub selection_contiguous: bool,
    /// Exact composed candidate commit persisted in the frozen manifest.
    pub head_commit: Option<String>,
    /// Exact composed tree SHA persisted in the frozen manifest.
    pub tree_sha: Option<String>,
    /// Immutable composed artifact digest persisted in the frozen manifest.
    pub artifact_digest: Option<String>,
    /// Exact task source commits included in the composed tree.
    pub source_commits: Vec<String>,
}

/// Owner-authorized provider secret binding passed to adapters with a dispatch request.
///
/// Bindings are loaded from the server's durable `environment_secret_bindings` table for the
/// owning project; they contain no secret values. A provider adapter refuses to resolve a secret
/// unless every configured destination has a matching active owner-authorized binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSecretBinding {
    /// Owning project.
    pub project_id: uuid::Uuid,
    /// Canonical provider name (`gitea_actions` or `generic_webhook`).
    pub provider: String,
    /// Non-secret secret reference.
    pub secret_ref: String,
    /// Normalized provider destination authorized for this project/ref.
    pub destination: String,
    /// Account that authorized the binding.
    pub authorized_by: uuid::Uuid,
}

/// One provider secret reference/destination requirement derived from non-secret provider config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSecretBindingRequirement {
    /// Canonical provider name.
    pub provider: String,
    /// Non-secret secret reference.
    pub secret_ref: String,
    /// Normalized provider destination.
    pub destination: String,
}

/// Non-secret request passed to provider adapters to compose and test a beta candidate tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderCandidateCompositionRequest {
    /// Owning project id.
    pub project_id: uuid::Uuid,
    /// Project slug (used for image/artifact naming when configured).
    pub project_slug: String,
    /// Target beta environment id.
    pub environment_id: uuid::Uuid,
    /// Target beta environment slug.
    pub environment_slug: String,
    /// Canonical composition request (base + exact selected task source commits).
    pub composition: CandidateCompositionRequest,
    /// Deterministic request digest used for idempotency/correlation.
    pub request_digest: String,
    /// Non-secret provider configuration.
    pub provider_config: Value,
    /// Owner-authorized secret bindings for the owning project (never secret values).
    pub secret_bindings: Vec<ProviderSecretBinding>,
}

impl ProviderCandidateCompositionRequest {
    /// Builds the canonical composition request with its deterministic digest.
    #[must_use]
    pub fn new(
        project_id: uuid::Uuid,
        project_slug: impl Into<String>,
        environment_id: uuid::Uuid,
        environment_slug: impl Into<String>,
        composition: CandidateCompositionRequest,
        provider_config: Value,
        secret_bindings: Vec<ProviderSecretBinding>,
    ) -> Self {
        let request_digest = candidate_composition_request_digest(&composition);
        Self {
            project_id,
            project_slug: project_slug.into(),
            environment_id,
            environment_slug: environment_slug.into(),
            composition,
            request_digest,
            provider_config,
            secret_bindings,
        }
    }
}

/// Non-secret dispatch request passed to provider adapters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderDeploymentRequest {
    /// Durable deployment id.
    pub deployment_id: uuid::Uuid,
    /// Environment id.
    pub environment_id: uuid::Uuid,
    /// Owning project id.
    pub project_id: uuid::Uuid,
    /// Project slug (used for image naming when configured).
    pub project_slug: String,
    /// Environment slug.
    pub environment_slug: String,
    /// Environment lane/kind.
    pub environment_kind: EnvironmentKind,
    /// Deployment source type.
    pub source_type: DeploymentSourceType,
    /// Source ref (branch/tag/task/candidate).
    pub source_ref: Option<String>,
    /// Exact commit sha (lowercase).
    pub commit_sha: String,
    /// Version/tag label.
    pub version_tag: Option<String>,
    /// Non-secret provider configuration.
    pub provider_config: Value,
    /// Server-verified candidate facts for candidate-sourced deployments.
    pub candidate_facts: Option<ProviderCandidateFacts>,
    /// Owner-authorized secret bindings for the owning project (never secret values).
    pub secret_bindings: Vec<ProviderSecretBinding>,
}

/// Rejects candidate provider requests that are not server-verified and contiguous.
///
/// # Errors
///
/// Returns [`ProviderError::Rejected`] with a stable non-secret code when a candidate deployment
/// lacks authoritative verification, has a noncontiguous selection or points at another commit.
pub fn validate_provider_request(request: &ProviderDeploymentRequest) -> Result<(), ProviderError> {
    if push::enabled(&request.provider_config) {
        return Err(ProviderError::InvalidConfig("observation_only"));
    }
    let candidate_scoped = request.source_type == DeploymentSourceType::Candidate
        || request.candidate_facts.is_some()
        || request.environment_kind == EnvironmentKind::Production;
    let Some(facts) = &request.candidate_facts else {
        if request.source_type == DeploymentSourceType::Candidate {
            return Err(ProviderError::Rejected(
                "candidate_verification_missing".to_owned(),
            ));
        }
        if candidate_scoped {
            return Err(ProviderError::Rejected(
                "candidate_identity_missing".to_owned(),
            ));
        }
        return Ok(());
    };
    if !facts.selection_contiguous {
        return Err(ProviderError::Rejected(
            "candidate_selection_noncontiguous".to_owned(),
        ));
    }
    if !facts.verified {
        return Err(ProviderError::Rejected("candidate_unverified".to_owned()));
    }
    if !facts
        .head_commit
        .as_deref()
        .is_some_and(|head| head.eq_ignore_ascii_case(&request.commit_sha))
    {
        return Err(ProviderError::Rejected(
            "candidate_head_mismatch".to_owned(),
        ));
    }
    if !facts.tree_sha.as_deref().is_some_and(is_full_commit_sha)
        || !facts
            .artifact_digest
            .as_deref()
            .is_some_and(atrium_core::environments::is_immutable_artifact_digest)
        || facts.source_commits.is_empty()
        || facts
            .source_commits
            .iter()
            .any(|commit| !is_full_commit_sha(commit))
    {
        return Err(ProviderError::Rejected(
            "candidate_identity_missing".to_owned(),
        ));
    }
    Ok(())
}

impl ProviderDeploymentRequest {
    /// Immutable approved candidate artifact digest bound to this dispatch, when candidate-scoped.
    #[must_use]
    pub fn approved_artifact_digest(&self) -> Option<&str> {
        self.candidate_facts
            .as_ref()
            .and_then(|facts| facts.artifact_digest.as_deref())
    }

    /// Immutable approved candidate tree SHA bound to this dispatch, when candidate-scoped.
    #[must_use]
    pub fn approved_tree_sha(&self) -> Option<&str> {
        self.candidate_facts
            .as_ref()
            .and_then(|facts| facts.tree_sha.as_deref())
    }

    /// Deterministic image tag derived from the exact commit when an image repository is set.
    #[must_use]
    pub fn image_tag(&self) -> Option<String> {
        let repository = self
            .provider_config
            .get("image_repository")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())?;
        let short = &self.commit_sha[..self.commit_sha.len().min(12)];
        Some(format!("{repository}:{short}"))
    }
}

/// Provider dispatch result persisted (non-secret) on the deployment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderDispatch {
    /// External CI/build run URL when known.
    pub external_run_url: Option<String>,
    /// Non-secret provider handle used for later poll/cancel/rollback calls.
    pub handle: Value,
    /// Raw provider status label (building/deploying/queued).
    pub provider_status: String,
}

/// Provider status phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderReportedStatus {
    /// Waiting/queued remotely.
    Pending,
    /// Build in progress.
    Building,
    /// Rollout/deploy in progress.
    Deploying,
    /// Confirmed success for exact commit/tag.
    Succeeded,
    /// Failed.
    Failed,
    /// Cancelled.
    Cancelled,
}

/// Typed provider/CI status report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderStatusReport {
    /// Reported phase.
    pub status: ProviderReportedStatus,
    /// Commit reported by the provider/CI.
    pub commit_sha: Option<String>,
    /// Version/tag reported by the provider/CI.
    pub version_tag: Option<String>,
    /// Exact image tag reported by the provider/CI (bound to the dispatch identity).
    pub image_tag: Option<String>,
    /// Immutable candidate artifact digest reported by the provider/CI (confirmed against the
    /// frozen candidate manifest for candidate, production and rollback deployments).
    pub artifact_digest: Option<String>,
    /// External run URL.
    pub external_run_url: Option<String>,
    /// Provider run identifier echoed by the status payload (bound to the dispatch handle).
    pub run_id: Option<String>,
    /// Redacted-safe short error code/message (service still redacts before persistence).
    pub error: Option<String>,
}

impl ProviderStatusReport {
    /// Convenience pending report.
    #[must_use]
    pub fn pending() -> Self {
        Self {
            status: ProviderReportedStatus::Pending,
            commit_sha: None,
            version_tag: None,
            image_tag: None,
            artifact_digest: None,
            external_run_url: None,
            run_id: None,
            error: None,
        }
    }

    /// Convenience succeeded report.
    #[must_use]
    pub fn succeeded(commit_sha: impl Into<String>, version_tag: Option<String>) -> Self {
        Self {
            status: ProviderReportedStatus::Succeeded,
            commit_sha: Some(commit_sha.into()),
            version_tag,
            image_tag: None,
            artifact_digest: None,
            external_run_url: None,
            run_id: None,
            error: None,
        }
    }

    /// Convenience failed report.
    #[must_use]
    pub fn failed(error: impl Into<String>) -> Self {
        Self {
            status: ProviderReportedStatus::Failed,
            commit_sha: None,
            version_tag: None,
            image_tag: None,
            artifact_digest: None,
            external_run_url: None,
            run_id: None,
            error: Some(error.into()),
        }
    }
}

/// Secret reference resolver (owner-side secret storage; never persisted by Atrium).
pub trait ProviderSecretResolver: Send + Sync {
    /// Resolves an allowed `secret://`/`env://`/`vault://`/`ref://` pointer to a runtime secret.
    fn resolve(&self, secret_ref: &str) -> Option<String>;
}

/// In-memory test secret resolver.
#[derive(Debug, Default)]
pub struct MapSecretResolver {
    values: BTreeMap<String, String>,
}

impl MapSecretResolver {
    /// Creates a resolver from reference -> secret pairs.
    #[must_use]
    pub fn new(values: impl IntoIterator<Item = (String, String)>) -> Self {
        Self {
            values: values.into_iter().collect(),
        }
    }
}

impl ProviderSecretResolver for MapSecretResolver {
    fn resolve(&self, secret_ref: &str) -> Option<String> {
        self.values.get(secret_ref).cloned()
    }
}

/// Owner-side environment secret resolver.
///
/// Supported references (all resolved only from namespaced `ATRIUM_*` variables so a project
/// manager can never point `secret_ref` at arbitrary server environment variables such as
/// database URLs or bootstrap credentials):
/// - `env://ATRIUM_SECRET_<NAME>` or `env://ATRIUM_REF_<NAME>` resolves that allowlisted variable.
/// - `secret://path/to/name` resolves `ATRIUM_SECRET_<NORMALIZED_PATH>` from the environment.
/// - `ref://name` resolves `ATRIUM_REF_<NORMALIZED_NAME>` from the environment.
///
/// `vault://` references require an owner-side vault integration and resolve to `None` here so
/// the deployment fails closed instead of dispatching unauthenticated.
#[derive(Debug, Default, Clone, Copy)]
pub struct EnvSecretResolver;

fn is_allowed_secret_env_name(name: &str) -> bool {
    (name.starts_with("ATRIUM_SECRET_") || name.starts_with("ATRIUM_REF_"))
        && name.len() <= 128
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn env_var_name_for_reference(secret_ref: &str) -> Option<String> {
    let trimmed = secret_ref.trim();
    if !is_allowed_secret_reference(trimmed) {
        return None;
    }
    let (scheme, rest) = trimmed.split_once("://")?;
    match scheme.to_ascii_lowercase().as_str() {
        "env" => {
            let name = rest.trim();
            is_allowed_secret_env_name(name).then(|| name.to_owned())
        }
        "secret" | "ref" => {
            let normalized: String = rest
                .chars()
                .map(|ch| {
                    if ch.is_ascii_alphanumeric() {
                        ch.to_ascii_uppercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            let normalized = normalized.trim_matches('_');
            if normalized.is_empty() {
                return None;
            }
            let prefix = if scheme.eq_ignore_ascii_case("secret") {
                "ATRIUM_SECRET_"
            } else {
                "ATRIUM_REF_"
            };
            Some(format!("{prefix}{normalized}"))
        }
        _ => None,
    }
}

impl ProviderSecretResolver for EnvSecretResolver {
    fn resolve(&self, secret_ref: &str) -> Option<String> {
        let name = env_var_name_for_reference(secret_ref)?;
        std::env::var(name)
            .ok()
            .filter(|value| !value.trim().is_empty())
    }
}

/// HTTP response returned by [`ProviderHttpTransport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderHttpResponse {
    /// HTTP status code.
    pub status: u16,
    /// Parsed JSON body (empty/non-JSON bodies become `Value::Null` or a string).
    pub body: Value,
    /// Optional `Location` header.
    pub location: Option<String>,
}

/// HTTP transport abstraction used by operational provider adapters.
pub trait ProviderHttpTransport: Send + Sync {
    /// Sends a prepared HTTP request and returns a bounded response descriptor.
    fn send<'a>(
        &'a self,
        request: &'a HttpRequestTemplate,
    ) -> ProviderFuture<'a, ProviderHttpResponse>;
}

/// Deterministic HTTP request template (headers may contain runtime secrets and must never be
/// persisted, logged, placed in events or returned by API handlers).
#[derive(Clone, PartialEq, Eq)]
pub struct HttpRequestTemplate {
    /// HTTP method.
    pub method: &'static str,
    /// Target URL.
    pub url: String,
    /// Request headers (may include runtime credentials).
    pub headers: BTreeMap<String, String>,
    /// JSON body.
    pub body: Value,
}

impl std::fmt::Debug for HttpRequestTemplate {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never render runtime credential headers through Debug (logs, test failure output).
        let mut headers = self.headers.clone();
        for (name, value) in &mut headers {
            let lower = name.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "authorization" | "cookie" | "set-cookie" | "proxy-authorization"
            ) || lower.contains("token")
                || lower.contains("secret")
                || lower.contains("signature")
            {
                "[redacted]".clone_into(value);
            }
        }
        formatter
            .debug_struct("HttpRequestTemplate")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &headers)
            .field("body", &self.body)
            .finish()
    }
}

/// Validates an outbound operational provider request before the transport sends it.
///
/// Defense in depth: even if an adapter or config path produced an unsafe URL/header, the real
/// transport refuses to send the request (and therefore never forwards runtime credentials to an
/// unauthorized/credentialed destination).
fn validate_outbound_request(request: &HttpRequestTemplate) -> Result<(), ProviderError> {
    if !matches!(request.method, "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
        return Err(ProviderError::InvalidConfig("http_method"));
    }
    if request.url.trim() != request.url
        || sanitize_provider_url(&request.url).is_none()
        || Url::parse(&request.url).is_err()
    {
        return Err(ProviderError::InvalidConfig("request_url"));
    }
    for (name, value) in &request.headers {
        if name.is_empty()
            || name
                .bytes()
                .any(|byte| byte.is_ascii_control() || byte == b':' || byte == b' ')
            || value.bytes().any(|byte| byte == b'\r' || byte == b'\n')
        {
            return Err(ProviderError::InvalidConfig("request_headers"));
        }
    }
    Ok(())
}

/// Operational HTTP transport backed by `reqwest` + rustls without redirects or proxies.
#[derive(Clone)]
pub struct ReqwestHttpTransport {
    client: reqwest::Client,
}

impl std::fmt::Debug for ReqwestHttpTransport {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ReqwestHttpTransport")
    }
}

impl ReqwestHttpTransport {
    /// Builds a client with a bounded timeout, no redirects and a fixed user agent.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::Unavailable`] if the HTTP client cannot be constructed.
    pub fn new() -> Result<Self, ProviderError> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .timeout(Duration::from_secs(15))
            .user_agent("Atrium-EnvironmentProvider/1.0")
            .build()
            .map_err(|_| ProviderError::Unavailable)?;
        Ok(Self { client })
    }

    /// Builds a client, returning `None` when construction fails.
    #[must_use]
    pub fn optional() -> Option<Arc<dyn ProviderHttpTransport>> {
        Self::new()
            .ok()
            .map(|client| Arc::new(client) as Arc<dyn ProviderHttpTransport>)
    }
}

impl ProviderHttpTransport for ReqwestHttpTransport {
    fn send<'a>(
        &'a self,
        request: &'a HttpRequestTemplate,
    ) -> ProviderFuture<'a, ProviderHttpResponse> {
        Box::pin(async move {
            validate_outbound_request(request)?;
            let method = reqwest::Method::from_bytes(request.method.as_bytes())
                .map_err(|_| ProviderError::InvalidConfig("http_method"))?;
            let mut builder = self.client.request(method, &request.url);
            for (name, value) in &request.headers {
                builder = builder.header(name, value);
            }
            if !request.body.is_null() {
                builder = builder.json(&request.body);
            }
            let mut response = builder
                .send()
                .await
                .map_err(|_| ProviderError::Unavailable)?;
            let status = response.status().as_u16();
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            if !(200..300).contains(&status) {
                return Err(ProviderError::Rejected(format!("http_status_{status}")));
            }
            // In particular, a failed publish job's log can be very large.
            // Bound the bytes consumed even when there is no Content-Length.
            let mut bytes = Vec::new();
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|_| ProviderError::Unavailable)?
            {
                if bytes.len().saturating_add(chunk.len()) > 8 * 1024 * 1024 {
                    return Err(ProviderError::Unavailable);
                }
                bytes.extend_from_slice(&chunk);
            }
            let text = String::from_utf8_lossy(&bytes);
            let body = if text.trim().is_empty() {
                Value::Null
            } else {
                serde_json::from_str(&text).unwrap_or_else(|_| Value::String(text.into_owned()))
            };
            Ok(ProviderHttpResponse {
                status,
                body,
                location,
            })
        })
    }
}

/// Deployment provider adapter interface.
pub trait DeploymentProvider: Send + Sync {
    /// Adapter name (stable, non-secret).
    fn name(&self) -> &'static str;

    /// Triggers a deployment and returns a non-secret dispatch descriptor.
    fn trigger<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
    ) -> ProviderFuture<'a, ProviderDispatch>;

    /// Polls deployment/CI status for a previously dispatched deployment.
    fn poll<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
        handle: &'a Value,
    ) -> ProviderFuture<'a, ProviderStatusReport>;

    /// Cancels an in-flight deployment.
    fn cancel<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
        handle: &'a Value,
    ) -> ProviderFuture<'a, ProviderStatusReport>;

    /// Triggers a rollback toward a previous exact commit/tag.
    fn rollback<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
        handle: &'a Value,
    ) -> ProviderFuture<'a, ProviderDispatch>;

    /// Composes and tests the exact selected candidate task tree before any beta dispatch.
    fn compose_candidate<'a>(
        &'a self,
        _request: &'a ProviderCandidateCompositionRequest,
    ) -> ProviderFuture<'a, CandidateCompositionReport> {
        Box::pin(async move {
            Err(ProviderError::Rejected(
                "candidate_composition_unsupported".to_owned(),
            ))
        })
    }
}

/// Deterministic fake provider configured via `provider_config.fake_outcome`.
///
/// Outcomes: `succeed` (default), `fail`, `pending`, `mismatch` (provider reports a different
/// commit; service must never mark succeeded), `deploying`, `cancel`, `missing_digest` (a
/// candidate-scoped success report without the immutable artifact digest) and `mismatch_digest`
/// (a candidate-scoped success report with a different artifact digest).
///
/// This adapter is test-only: [`EnvironmentProviderRegistry::default`] does not register it.
#[derive(Debug, Default)]
pub struct FakeProvider;

impl FakeProvider {
    /// Returns the configured fake outcome label.
    #[must_use]
    pub fn outcome(request: &ProviderDeploymentRequest) -> String {
        request
            .provider_config
            .get("fake_outcome")
            .and_then(Value::as_str)
            .unwrap_or("succeed")
            .to_ascii_lowercase()
    }

    fn run_id_for(request: &ProviderDeploymentRequest) -> String {
        format!("fake-{}", request.deployment_id)
    }

    fn handle_for(request: &ProviderDeploymentRequest) -> Value {
        json!({
            "provider": "fake",
            "deployment_id": request.deployment_id.to_string(),
            "environment_id": request.environment_id.to_string(),
            "dispatched": true,
            "outcome": Self::outcome(request),
            "run_id": Self::run_id_for(request),
            "commit_sha": request.commit_sha,
            "version_tag": request.version_tag,
            "image_tag": request.image_tag(),
            "artifact_digest": request.approved_artifact_digest(),
            "environment_slug": request.environment_slug,
        })
    }

    fn trigger_sync(request: &ProviderDeploymentRequest) -> ProviderDispatch {
        let handle = Self::handle_for(request);
        ProviderDispatch {
            external_run_url: Some(format!(
                "https://provider.fake.invalid/{}/deployments/{}",
                request.project_slug, request.deployment_id
            )),
            handle,
            provider_status: "building".to_owned(),
        }
    }

    /// Deterministic composed tree identity used by the test-only fake provider.
    ///
    /// The identity binds the canonical composition request digest, base commit and exact source
    /// commits so tests can assert beta/production deployments use the composed identity rather
    /// than an individual merge commit.
    #[must_use]
    pub fn candidate_identity(
        request: &ProviderCandidateCompositionRequest,
    ) -> (String, String, String) {
        let composed = Sha256::digest(format!(
            "atrium.fake.candidate.commit.v1\0{}\0{}\0{}",
            request.request_digest,
            request.composition.base_commit,
            request
                .composition
                .tasks
                .iter()
                .map(|task| task.head_commit.as_str())
                .collect::<Vec<_>>()
                .join(",")
        ));
        let composed_sha: String =
            composed
                .iter()
                .take(20)
                .fold(String::with_capacity(40), |mut acc, byte| {
                    use std::fmt::Write as _;
                    let _ = write!(&mut acc, "{byte:02x}");
                    acc
                });
        let tree = Sha256::digest(format!(
            "atrium.fake.candidate.tree.v1\0{}",
            request.request_digest
        ));
        let tree_sha: String =
            tree.iter()
                .take(20)
                .fold(String::with_capacity(40), |mut acc, byte| {
                    use std::fmt::Write as _;
                    let _ = write!(&mut acc, "{byte:02x}");
                    acc
                });
        let artifact = format!(
            "sha256:{}",
            Sha256::digest(format!(
                "atrium.fake.candidate.artifact.v1\0{}",
                request.request_digest
            ))
            .iter()
            .fold(String::with_capacity(64), |mut acc, byte| {
                use std::fmt::Write as _;
                let _ = write!(&mut acc, "{byte:02x}");
                acc
            })
        );
        (composed_sha, tree_sha, artifact)
    }

    fn candidate_outcome(request: &ProviderCandidateCompositionRequest) -> String {
        config_str_value(&request.provider_config, "fake_candidate_outcome")
            .unwrap_or("succeed")
            .to_ascii_lowercase()
    }

    fn compose_sync(request: &ProviderCandidateCompositionRequest) -> CandidateCompositionReport {
        let source_commits: Vec<String> = request
            .composition
            .tasks
            .iter()
            .map(|task| task.head_commit.clone())
            .collect();
        let request_base = request.composition.base_commit.trim().to_ascii_lowercase();
        let mut verified_ancestors = std::collections::BTreeSet::new();
        if is_full_commit_sha(&request_base) {
            verified_ancestors.insert(request_base.clone());
        }
        for task in &request.composition.tasks {
            for commit in [&task.base_commit, &task.head_commit] {
                let normalized = commit.trim().to_ascii_lowercase();
                if is_full_commit_sha(&normalized) {
                    verified_ancestors.insert(normalized);
                }
            }
        }
        let outcome = Self::candidate_outcome(request);
        if outcome == "conflict" {
            return CandidateCompositionReport {
                status: CandidateCompositionStatus::Conflict,
                composed_commit_sha: None,
                tree_sha: None,
                artifact_digest: None,
                source_commits: Vec::new(),
                base_commit: None,
                verified_ancestors: Vec::new(),
                test_summary: None,
                conflicts: vec!["fake_composition_conflict".to_owned()],
                error: None,
            };
        }
        if outcome == "tests_failed" {
            return CandidateCompositionReport {
                status: CandidateCompositionStatus::TestsFailed,
                composed_commit_sha: None,
                tree_sha: None,
                artifact_digest: None,
                source_commits,
                base_commit: None,
                verified_ancestors: Vec::new(),
                test_summary: Some("fake composed candidate tests failed".to_owned()),
                conflicts: Vec::new(),
                error: Some("candidate_tests_failed".to_owned()),
            };
        }
        if outcome == "fail" {
            return CandidateCompositionReport {
                status: CandidateCompositionStatus::Failed,
                composed_commit_sha: None,
                tree_sha: None,
                artifact_digest: None,
                source_commits: Vec::new(),
                base_commit: None,
                verified_ancestors: Vec::new(),
                test_summary: None,
                conflicts: Vec::new(),
                error: Some("fake_candidate_composition_failed".to_owned()),
            };
        }
        let (composed_sha, tree_sha, artifact_digest) = Self::candidate_identity(request);
        let (composed_commit_sha, tree_sha, artifact_digest, source_commits) =
            if outcome == "missing_identity" {
                (None, None, None, source_commits)
            } else if outcome == "mismatch_sources" {
                (
                    Some(composed_sha),
                    Some(tree_sha),
                    Some(artifact_digest),
                    vec!["f".repeat(40)],
                )
            } else {
                (
                    Some(composed_sha),
                    Some(tree_sha),
                    Some(artifact_digest),
                    source_commits,
                )
            };
        let base_commit = if outcome == "wrong_base" {
            Some("f".repeat(40))
        } else if outcome == "missing_base" {
            None
        } else {
            Some(request_base.clone())
        };
        let verified_ancestors = if outcome == "unverified_ancestry" {
            vec![request_base]
        } else {
            verified_ancestors.into_iter().collect()
        };
        CandidateCompositionReport {
            status: CandidateCompositionStatus::Succeeded,
            composed_commit_sha,
            tree_sha,
            artifact_digest,
            source_commits,
            base_commit,
            verified_ancestors,
            test_summary: Some(format!(
                "fake composed candidate: {} task(s) tested",
                request.composition.tasks.len()
            )),
            conflicts: Vec::new(),
            error: None,
        }
    }

    fn poll_sync(request: &ProviderDeploymentRequest) -> ProviderStatusReport {
        let outcome = Self::outcome(request);
        let mut report = match outcome.as_str() {
            "fail" => ProviderStatusReport {
                status: ProviderReportedStatus::Failed,
                commit_sha: Some(request.commit_sha.clone()),
                version_tag: request.version_tag.clone(),
                image_tag: request.image_tag(),
                artifact_digest: None,
                external_run_url: None,
                run_id: None,
                error: Some("fake_provider_failure".to_owned()),
            },
            "pending" => ProviderStatusReport::pending(),
            "deploying" => ProviderStatusReport {
                status: ProviderReportedStatus::Deploying,
                commit_sha: Some(request.commit_sha.clone()),
                version_tag: request.version_tag.clone(),
                image_tag: request.image_tag(),
                artifact_digest: None,
                external_run_url: None,
                run_id: None,
                error: None,
            },
            "mismatch" => ProviderStatusReport {
                status: ProviderReportedStatus::Succeeded,
                commit_sha: Some("f".repeat(40)),
                version_tag: request.version_tag.clone(),
                image_tag: request.image_tag(),
                artifact_digest: None,
                external_run_url: None,
                run_id: None,
                error: None,
            },
            "missing_digest" => ProviderStatusReport {
                status: ProviderReportedStatus::Succeeded,
                commit_sha: Some(request.commit_sha.clone()),
                version_tag: request.version_tag.clone(),
                image_tag: request.image_tag(),
                artifact_digest: None,
                external_run_url: None,
                run_id: None,
                error: None,
            },
            "mismatch_digest" => ProviderStatusReport {
                status: ProviderReportedStatus::Succeeded,
                commit_sha: Some(request.commit_sha.clone()),
                version_tag: request.version_tag.clone(),
                image_tag: request.image_tag(),
                artifact_digest: Some(format!("sha256:{}", "f".repeat(64))),
                external_run_url: None,
                run_id: None,
                error: None,
            },
            "cancel" => ProviderStatusReport {
                status: ProviderReportedStatus::Cancelled,
                commit_sha: Some(request.commit_sha.clone()),
                version_tag: request.version_tag.clone(),
                image_tag: request.image_tag(),
                artifact_digest: None,
                external_run_url: None,
                run_id: None,
                error: Some("cancelled".to_owned()),
            },
            _ => {
                let mut report = ProviderStatusReport::succeeded(
                    request.commit_sha.clone(),
                    request.version_tag.clone(),
                );
                report.image_tag = request.image_tag();
                report
            }
        };
        report.run_id = Some(Self::run_id_for(request));
        match outcome.as_str() {
            "missing_digest" | "mismatch_digest" => {}
            _ => {
                report.artifact_digest = request
                    .candidate_facts
                    .as_ref()
                    .and_then(|facts| facts.artifact_digest.clone());
            }
        }
        report
    }
}

impl DeploymentProvider for FakeProvider {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn trigger<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
    ) -> ProviderFuture<'a, ProviderDispatch> {
        Box::pin(async move {
            validate_provider_request(request)?;
            Ok(Self::trigger_sync(request))
        })
    }

    fn poll<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
        handle: &'a Value,
    ) -> ProviderFuture<'a, ProviderStatusReport> {
        Box::pin(async move {
            validate_provider_request(request)?;
            validate_dispatch_handle(request, handle, "fake")?;
            Ok(Self::poll_sync(request))
        })
    }

    fn cancel<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
        _handle: &'a Value,
    ) -> ProviderFuture<'a, ProviderStatusReport> {
        Box::pin(async move {
            validate_provider_request(request)?;
            Ok(ProviderStatusReport {
                status: ProviderReportedStatus::Cancelled,
                commit_sha: Some(request.commit_sha.clone()),
                version_tag: request.version_tag.clone(),
                image_tag: request.image_tag(),
                artifact_digest: request
                    .candidate_facts
                    .as_ref()
                    .and_then(|facts| facts.artifact_digest.clone()),
                external_run_url: None,
                run_id: Some(Self::run_id_for(request)),
                error: Some("cancelled".to_owned()),
            })
        })
    }

    fn rollback<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
        _handle: &'a Value,
    ) -> ProviderFuture<'a, ProviderDispatch> {
        Box::pin(async move {
            validate_provider_request(request)?;
            Ok(Self::trigger_sync(request))
        })
    }

    fn compose_candidate<'a>(
        &'a self,
        request: &'a ProviderCandidateCompositionRequest,
    ) -> ProviderFuture<'a, CandidateCompositionReport> {
        Box::pin(async move {
            if request.composition.tasks.is_empty() {
                return Err(ProviderError::Rejected(
                    "candidate_composition_empty".to_owned(),
                ));
            }
            Ok(Self::compose_sync(request))
        })
    }
}

/// Computes lowercase hex HMAC-SHA256 for a message (no external crate required).
#[must_use]
pub fn hmac_sha256_hex(secret: &[u8], message: &[u8]) -> String {
    const BLOCK: usize = 64;
    let mut key = [0_u8; BLOCK];
    if secret.len() > BLOCK {
        let digest = Sha256::digest(secret);
        key[..digest.len()].copy_from_slice(&digest);
    } else {
        key[..secret.len()].copy_from_slice(secret);
    }
    let mut inner_pad = [0x36_u8; BLOCK];
    let mut outer_pad = [0x5c_u8; BLOCK];
    for index in 0..BLOCK {
        inner_pad[index] ^= key[index];
        outer_pad[index] ^= key[index];
    }
    let mut inner = Sha256::new();
    inner.update(inner_pad);
    inner.update(message);
    let inner_digest = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(outer_pad);
    outer.update(inner_digest);
    outer
        .finalize()
        .iter()
        .fold(String::with_capacity(64), |mut acc, byte| {
            use std::fmt::Write as _;
            let _ = write!(&mut acc, "{byte:02x}");
            acc
        })
}

/// Verifies `sha256=<hex>` signature header against body using constant-time comparison.
#[must_use]
pub fn verify_signature(secret: &[u8], body: &[u8], signature_header: &str) -> bool {
    let Some(provided) = signature_header.strip_prefix("sha256=") else {
        return false;
    };
    let expected = hmac_sha256_hex(secret, body);
    provided.as_bytes().ct_eq(expected.as_bytes()).into()
}

fn config_str<'a>(request: &'a ProviderDeploymentRequest, key: &str) -> Option<&'a str> {
    config_str_value(&request.provider_config, key)
}

fn config_str_value<'a>(config: &'a Value, key: &str) -> Option<&'a str> {
    config
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn validate_http_url(raw: &str, config_key: &'static str) -> Result<String, ProviderError> {
    let trimmed = raw.trim();
    if sanitize_provider_url(trimmed).is_none() || Url::parse(trimmed).is_err() {
        return Err(ProviderError::InvalidConfig(config_key));
    }
    Ok(trimmed.trim_end_matches('/').to_owned())
}

/// Canonical provider label for supported operational adapters and the test-only fake provider.
#[must_use]
pub fn canonical_provider_name(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "gitea" | "gitea_actions" => Some("gitea_actions"),
        "webhook" | "generic_webhook" => Some("generic_webhook"),
        "push_evidence" => Some("push_evidence"),
        "fake" => Some("fake"),
        _ => None,
    }
}

fn config_url_alias_field(
    config: &Value,
    keys: &[&str],
    error_key: &'static str,
) -> Result<Option<String>, ProviderError> {
    let Some(object) = config.as_object() else {
        return Ok(None);
    };
    let mut found: Option<String> = None;
    // Every supplied alias key is compared, including differently-cased key variants, so a
    // credential binding or adapter can never silently ignore a second supplied destination.
    for (key, value) in object {
        if !keys.iter().any(|alias| alias.eq_ignore_ascii_case(key)) {
            continue;
        }
        let Some(raw) = value.as_str() else {
            return Err(ProviderError::InvalidConfig(error_key));
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let validated = validate_http_url(trimmed, error_key)?;
        if let Some(existing) = &found {
            if existing != &validated {
                // URL alias fields must never disagree: secret bindings are derived from the
                // canonical destination, so a conflicting alias could authorize one destination
                // while the adapter sends the owner-bound secret to another.
                return Err(ProviderError::InvalidConfig("conflicting_url_aliases"));
            }
        } else {
            found = Some(validated);
        }
    }
    Ok(found)
}

/// Derives owner-authorized secret binding requirements from non-secret provider configuration.
///
/// Destinations are normalized canonical URLs: the Gitea repository destination
/// (`<base_url>/<repository>`) or every configured generic webhook/status/cancel URL. Configs
/// without a `secret_ref` require no secret binding; a `secret_ref` on an incomplete or fake
/// provider config fails closed.
///
/// # Errors
///
/// Returns [`ProviderError::InvalidConfig`] for malformed secret references, destinations or
/// incomplete provider config.
pub fn provider_secret_binding_requirements(
    config: &Value,
) -> Result<Vec<ProviderSecretBindingRequirement>, ProviderError> {
    let observer = push::enabled(config)
        .then(|| push::Config::parse(config))
        .transpose()?;
    let Some(reference) = config.get("secret_ref") else {
        return Ok(Vec::new());
    };
    let secret_ref = reference
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(ProviderError::InvalidConfig("secret_ref"))?;
    if looks_like_raw_secret(secret_ref) || !is_allowed_secret_reference(secret_ref) {
        return Err(ProviderError::InvalidConfig("secret_ref"));
    }
    let provider_raw = config
        .get("provider")
        .and_then(Value::as_str)
        .and_then(canonical_provider_name)
        .ok_or(ProviderError::InvalidConfig("provider"))?;
    let mut destinations = Vec::new();
    match provider_raw {
        "gitea_actions" => {
            let base = config_url_alias_field(config, &["base_url", "gitea_url"], "base_url")?
                .ok_or(ProviderError::InvalidConfig("base_url"))?;
            let repository = config
                .get("repository")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| {
                    !value.is_empty()
                        && !value.contains("..")
                        && !value.starts_with('/')
                        && !value.ends_with('/')
                        && value.contains('/')
                        && !value
                            .chars()
                            .any(|ch| ch.is_control() || ch.is_whitespace())
                })
                .ok_or(ProviderError::InvalidConfig("repository"))?;
            let destination = format!(
                "{}/{}",
                base.trim_end_matches('/'),
                repository.trim_matches('/')
            );
            destinations.push(validate_http_url(&destination, "base_url")?);
        }
        "generic_webhook" => {
            let webhook = config_url_alias_field(config, &["webhook_url", "url"], "webhook_url")?
                .ok_or(ProviderError::InvalidConfig("webhook_url"))?;
            destinations.push(webhook);
            // Operational webhooks must have a working confirmation path: the CI status URL is
            // the only way a dispatched deployment can be confirmed as succeeded. Requiring it
            // here also requires its owner-authorized secret binding.
            let status_url = config_url_alias_field(config, &["status_url"], "status_url")?
                .ok_or(ProviderError::InvalidConfig("status_url"))?;
            if !destinations.contains(&status_url) {
                destinations.push(status_url);
            }
            if let Some(value) = config_url_alias_field(config, &["cancel_url"], "cancel_url")?
                && !destinations.contains(&value)
            {
                destinations.push(value);
            }
        }
        _ => return Err(ProviderError::InvalidConfig("secret_ref")),
    }
    let mut requirements: Vec<_> = destinations
        .into_iter()
        .map(|destination| ProviderSecretBindingRequirement {
            provider: provider_raw.to_owned(),
            secret_ref: secret_ref.to_owned(),
            destination,
        })
        .collect();
    if let Some(observer) = observer {
        requirements.push(observer.evidence_binding());
    }
    Ok(requirements)
}

/// Returns true when every secret binding requirement for `config` is covered by an active
/// owner-authorized binding in `bindings` for `project_id`.
#[must_use]
pub fn provider_secret_bindings_cover(
    project_id: uuid::Uuid,
    config: &Value,
    bindings: &[ProviderSecretBinding],
) -> bool {
    let Ok(requirements) = provider_secret_binding_requirements(config) else {
        return false;
    };
    requirements.iter().all(|requirement| {
        bindings.iter().any(|binding| {
            binding.project_id == project_id
                && canonical_provider_name(&binding.provider) == Some(requirement.provider.as_str())
                && binding.secret_ref == requirement.secret_ref
                && binding.destination == requirement.destination
        })
    })
}

/// Resolves a non-secret `secret_ref` only after every requirement derived from `config` is
/// covered by an active owner-authorized project/destination binding.
///
/// # Errors
///
/// Returns [`ProviderError::InvalidConfig`] with `secret_ref`, `secret_binding_denied` or
/// `secret_unavailable` when the reference/config/binding/resolver fails closed.
pub fn resolve_bound_provider_secret(
    project_id: uuid::Uuid,
    config: &Value,
    secret_bindings: &[ProviderSecretBinding],
    resolver: Option<&dyn ProviderSecretResolver>,
) -> Result<String, ProviderError> {
    resolve_required_secret_for_config(project_id, config, secret_bindings, resolver)
}

fn resolve_required_secret_for_config(
    project_id: uuid::Uuid,
    config: &Value,
    secret_bindings: &[ProviderSecretBinding],
    resolver: Option<&dyn ProviderSecretResolver>,
) -> Result<String, ProviderError> {
    let secret_ref = config
        .get("secret_ref")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(ProviderError::InvalidConfig("secret_ref"))?;
    if looks_like_raw_secret(secret_ref) || !is_allowed_secret_reference(secret_ref) {
        return Err(ProviderError::InvalidConfig("secret_ref"));
    }
    let requirements = provider_secret_binding_requirements(config)?;
    if requirements.is_empty() {
        return Err(ProviderError::InvalidConfig("secret_ref"));
    }
    if !provider_secret_bindings_cover(project_id, config, secret_bindings) {
        return Err(ProviderError::InvalidConfig("secret_binding_denied"));
    }
    resolver
        .and_then(|resolver| resolver.resolve(secret_ref))
        .ok_or(ProviderError::InvalidConfig("secret_unavailable"))
}

fn resolve_required_secret(
    request: &ProviderDeploymentRequest,
    resolver: Option<&dyn ProviderSecretResolver>,
) -> Result<String, ProviderError> {
    resolve_required_secret_for_config(
        request.project_id,
        &request.provider_config,
        &request.secret_bindings,
        resolver,
    )
}

fn gitea_workflow(request: &ProviderDeploymentRequest) -> String {
    config_str(request, "workflow")
        .unwrap_or(".gitea/workflows/deploy.yml")
        .trim_start_matches('/')
        .to_owned()
}

fn gitea_ref(request: &ProviderDeploymentRequest) -> String {
    config_str(request, "ref")
        .or_else(|| request.source_ref.as_deref())
        .unwrap_or("dev")
        .to_owned()
}

fn gitea_base_url(request: &ProviderDeploymentRequest) -> Result<String, ProviderError> {
    config_url_alias_field(
        &request.provider_config,
        &["base_url", "gitea_url"],
        "base_url",
    )?
    .ok_or(ProviderError::InvalidConfig("base_url"))
}

fn gitea_repository(request: &ProviderDeploymentRequest) -> Result<String, ProviderError> {
    let repository = config_str(request, "repository")
        .ok_or(ProviderError::InvalidConfig("repository"))?
        .to_owned();
    if repository.contains("..")
        || repository.starts_with('/')
        || repository.ends_with('/')
        || !repository.contains('/')
    {
        return Err(ProviderError::InvalidConfig("repository"));
    }
    Ok(repository)
}

fn gitea_external_run_url(
    request: &ProviderDeploymentRequest,
) -> Result<Option<String>, ProviderError> {
    let base = gitea_base_url(request)?;
    let repository = gitea_repository(request)?;
    let workflow = gitea_workflow(request);
    Ok(sanitize_provider_url(&format!(
        "{base}/{repository}/actions?workflow={workflow}"
    )))
}

fn gitea_dispatch_body(request: &ProviderDeploymentRequest) -> Value {
    let source_commits = request
        .candidate_facts
        .as_ref()
        .map_or_else(String::new, |facts| facts.source_commits.join(","));
    json!({
        "ref": gitea_ref(request),
        "inputs": {
            "commit_sha": request.commit_sha,
            "version_tag": request.version_tag.clone().unwrap_or_default(),
            "image_tag": request.image_tag().unwrap_or_default(),
            "environment": request.environment_slug,
            "environment_kind": request.environment_kind.as_str(),
            "artifact_digest": request.approved_artifact_digest().unwrap_or_default(),
            "tree_sha": request.approved_tree_sha().unwrap_or_default(),
            "source_commits": source_commits,
        }
    })
}

/// Builds the signed Gitea Actions `workflow_dispatch` HTTP request.
///
/// # Errors
///
/// Returns [`ProviderError::InvalidConfig`] when repository/base URL/secret reference is missing
/// or the secret is unavailable.
pub fn build_gitea_dispatch_request(
    request: &ProviderDeploymentRequest,
    secret_resolver: Option<&dyn ProviderSecretResolver>,
) -> Result<HttpRequestTemplate, ProviderError> {
    validate_provider_request(request)?;
    let base = gitea_base_url(request)?;
    let repository = gitea_repository(request)?;
    let workflow = gitea_workflow(request);
    if workflow.contains("..") || workflow.starts_with('/') {
        return Err(ProviderError::InvalidConfig("workflow"));
    }
    let secret = resolve_required_secret(request, secret_resolver)?;
    let body = gitea_dispatch_body(request);
    let body_bytes = serde_json::to_vec(&body).map_err(|_| ProviderError::Unavailable)?;
    let signature = hmac_sha256_hex(secret.as_bytes(), &body_bytes);
    let mut headers = BTreeMap::new();
    headers.insert("Content-Type".to_owned(), "application/json".to_owned());
    headers.insert("Authorization".to_owned(), format!("token {secret}"));
    headers.insert(
        "X-Atrium-Signature".to_owned(),
        format!("sha256={signature}"),
    );
    headers.insert("X-Atrium-Event".to_owned(), "workflow_dispatch".to_owned());
    Ok(HttpRequestTemplate {
        method: "POST",
        url: format!("{base}/api/v1/repos/{repository}/actions/workflows/{workflow}/dispatches"),
        headers,
        body,
    })
}

fn gitea_candidate_workflow(config: &Value) -> String {
    config_str_value(config, "candidate_workflow")
        .unwrap_or("candidate.yml")
        .trim_start_matches('/')
        .to_owned()
}

/// Builds the signed Gitea Actions `workflow_dispatch` request for candidate composition/tests.
///
/// # Errors
///
/// Returns [`ProviderError::InvalidConfig`] when repository/base URL/secret reference is invalid
/// or the secret is unavailable/binding-denied.
pub fn build_gitea_candidate_compose_request(
    request: &ProviderCandidateCompositionRequest,
    secret_resolver: Option<&dyn ProviderSecretResolver>,
) -> Result<HttpRequestTemplate, ProviderError> {
    let config = &request.provider_config;
    if push::enabled(config) {
        return Err(ProviderError::InvalidConfig("observation_only"));
    }
    let base = config_url_alias_field(config, &["base_url", "gitea_url"], "base_url")?
        .ok_or(ProviderError::InvalidConfig("base_url"))?;
    let repository = config_str_value(config, "repository")
        .ok_or(ProviderError::InvalidConfig("repository"))?
        .to_owned();
    if repository.contains("..")
        || repository.starts_with('/')
        || repository.ends_with('/')
        || !repository.contains('/')
    {
        return Err(ProviderError::InvalidConfig("repository"));
    }
    let workflow = gitea_candidate_workflow(config);
    if workflow.is_empty() || workflow.contains("..") || workflow.starts_with('/') {
        return Err(ProviderError::InvalidConfig("candidate_workflow"));
    }
    let secret = resolve_required_secret_for_config(
        request.project_id,
        config,
        &request.secret_bindings,
        secret_resolver,
    )?;
    let tasks_json = serde_json::to_string(&request.composition.tasks)
        .map_err(|_| ProviderError::Unavailable)?;
    let body = json!({
        "ref": config_str_value(config, "ref").unwrap_or("dev"),
        "inputs": {
            "candidate_request_digest": request.request_digest,
            "candidate_name": request.composition.name,
            "base_commit": request.composition.base_commit,
            "tasks": tasks_json,
            "project_id": request.project_id.to_string(),
            "environment_id": request.environment_id.to_string(),
            "environment": request.environment_slug,
        }
    });
    let body_bytes = serde_json::to_vec(&body).map_err(|_| ProviderError::Unavailable)?;
    let signature = hmac_sha256_hex(secret.as_bytes(), &body_bytes);
    let mut headers = BTreeMap::new();
    headers.insert("Content-Type".to_owned(), "application/json".to_owned());
    headers.insert("Accept".to_owned(), "application/json".to_owned());
    headers.insert("Authorization".to_owned(), format!("token {secret}"));
    headers.insert(
        "X-Atrium-Signature".to_owned(),
        format!("sha256={signature}"),
    );
    headers.insert("X-Atrium-Event".to_owned(), "candidate.compose".to_owned());
    Ok(HttpRequestTemplate {
        method: "POST",
        url: format!("{base}/api/v1/repos/{repository}/actions/workflows/{workflow}/dispatches"),
        headers,
        body,
    })
}

/// Builds the signed generic webhook request for synchronous candidate composition/tests.
///
/// # Errors
///
/// Returns [`ProviderError::InvalidConfig`] when the webhook URL or secret is invalid/unavailable.
pub fn build_webhook_candidate_compose_request(
    request: &ProviderCandidateCompositionRequest,
    secret_resolver: Option<&dyn ProviderSecretResolver>,
) -> Result<HttpRequestTemplate, ProviderError> {
    let config = &request.provider_config;
    let url = config_url_alias_field(config, &["webhook_url", "url"], "webhook_url")?
        .ok_or(ProviderError::InvalidConfig("webhook_url"))?;
    let secret = resolve_required_secret_for_config(
        request.project_id,
        config,
        &request.secret_bindings,
        secret_resolver,
    )?;
    let body = json!({
        "event": "candidate.compose",
        "candidate_request_digest": request.request_digest,
        "candidate_name": request.composition.name,
        "project_id": request.project_id,
        "project_slug": request.project_slug,
        "environment_id": request.environment_id,
        "environment_slug": request.environment_slug,
        "base_commit": request.composition.base_commit,
        "tasks": request.composition.tasks,
    });
    let body_bytes = serde_json::to_vec(&body).map_err(|_| ProviderError::Unavailable)?;
    let signature = hmac_sha256_hex(secret.as_bytes(), &body_bytes);
    let mut headers = BTreeMap::new();
    headers.insert("Content-Type".to_owned(), "application/json".to_owned());
    headers.insert("Accept".to_owned(), "application/json".to_owned());
    headers.insert(
        "X-Atrium-Signature".to_owned(),
        format!("sha256={signature}"),
    );
    headers.insert("X-Atrium-Event".to_owned(), "candidate.compose".to_owned());
    headers.insert(
        "X-Atrium-Delivery".to_owned(),
        request.request_digest.clone(),
    );
    Ok(HttpRequestTemplate {
        method: "POST",
        url,
        headers,
        body,
    })
}

fn normalized_provider_status(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(|raw| raw.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}

fn is_pending_composition_status(status: &str) -> bool {
    matches!(
        status,
        "pending" | "queued" | "waiting" | "running" | "in_progress"
    )
}

fn is_failed_composition_status(status: &str) -> bool {
    matches!(
        status,
        "failed"
            | "failure"
            | "error"
            | "timed_out"
            | "cancelled"
            | "canceled"
            | "startup_failure"
            | "skipped"
            | "neutral"
            | "action_required"
            | "stale"
    )
}

/// Collects scalar identity evidence across all nested/outer report levels.
///
/// Every level that carries the field must agree; disagreement or malformed values fail closed
/// (`Err(())`) instead of silently preferring the nested or outer report.
fn composition_scalar_evidence(
    levels: &[&serde_json::Map<String, Value>],
    keys: &[&str],
) -> Result<Option<String>, ()> {
    let mut found: Option<String> = None;
    for level in levels {
        for key in keys {
            let Some(value) = level.get(*key) else {
                continue;
            };
            let Some(raw) = value.as_str() else {
                return Err(());
            };
            let normalized = raw.trim();
            if normalized.is_empty() {
                return Err(());
            }
            let normalized = normalized.to_ascii_lowercase();
            if let Some(existing) = &found {
                if existing != &normalized {
                    return Err(());
                }
            } else {
                found = Some(normalized);
            }
        }
    }
    Ok(found)
}

/// Collects commit-list evidence across all nested/outer report levels, requiring agreement.
fn composition_array_evidence(
    levels: &[&serde_json::Map<String, Value>],
    keys: &[&str],
) -> Result<Option<Vec<String>>, ()> {
    let mut found: Option<(BTreeSet<String>, Vec<String>)> = None;
    for level in levels {
        for key in keys {
            let Some(value) = level.get(*key) else {
                continue;
            };
            let Some(items) = value.as_array() else {
                return Err(());
            };
            let mut set = BTreeSet::new();
            let mut list = Vec::with_capacity(items.len());
            for item in items {
                let Some(raw) = item.as_str() else {
                    return Err(());
                };
                let normalized = raw.trim().to_ascii_lowercase();
                if normalized.is_empty() || !set.insert(normalized.clone()) {
                    return Err(());
                }
                list.push(normalized);
            }
            if let Some((existing_set, _)) = &found {
                if existing_set != &set {
                    return Err(());
                }
            } else {
                found = Some((set, list));
            }
        }
    }
    Ok(found.map(|(_, list)| list))
}

fn composition_conflict_evidence(
    levels: &[&serde_json::Map<String, Value>],
) -> Result<Vec<String>, ()> {
    let mut conflicts = Vec::new();
    for level in levels {
        for key in ["conflicts", "conflict_paths"] {
            let Some(value) = level.get(key) else {
                continue;
            };
            let Some(items) = value.as_array() else {
                return Err(());
            };
            for item in items {
                let Some(raw) = item.as_str() else {
                    return Err(());
                };
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    return Err(());
                }
                conflicts.push(trimmed.to_owned());
            }
        }
    }
    Ok(conflicts)
}

/// Parses a provider/CI composition payload into a composition report.
///
/// Fail-closed rules across nested and outer reports:
/// - Every report level (the outer envelope and any nested `composition` objects) is validated;
///   failure/pending/error/conflict/test evidence at any level cannot be overridden by a
///   success-looking report at another level.
/// - Scalar and commit-list identity evidence (head/tree/artifact/base/source commits/verified
///   ancestors) must agree across levels whenever more than one level carries it; any mismatch or
///   malformed evidence fails closed.
/// - Non-terminal pending/queued/running responses are not final reports (`Ok(None)`), so async
///   adapters keep polling and webhook adapters fail closed for a missing report.
/// - A final success report must carry an explicit success status and explicitly confirm
///   `tests_passed: true` at every level that states it; a missing test confirmation is surfaced
///   as `TestsFailed` instead of being trusted.
/// - Provider summaries/errors are secret-redacted before leaving the adapter.
///
/// # Errors
///
/// Returns [`ProviderError::Rejected`] when the payload explicitly echoes a different request
/// digest than the one dispatched.
pub fn parse_candidate_composition_body(
    body: &Value,
    request: &ProviderCandidateCompositionRequest,
) -> Result<Option<CandidateCompositionReport>, ProviderError> {
    let Some(root) = body.as_object() else {
        return Ok(None);
    };
    let mut levels: Vec<&serde_json::Map<String, Value>> = vec![root];
    let mut nested_invalid = false;
    loop {
        let current = *levels.last().expect("levels is non-empty");
        match current.get("composition") {
            None | Some(Value::Null) => break,
            Some(Value::Object(inner)) => {
                if levels.len() >= 8 {
                    nested_invalid = true;
                    break;
                }
                levels.push(inner);
            }
            Some(_) => {
                nested_invalid = true;
                break;
            }
        }
    }
    for level in &levels {
        for key in ["candidate_request_digest", "request_digest"] {
            if let Some(reported) = level.get(key) {
                let Some(reported) = reported.as_str() else {
                    return Err(ProviderError::Rejected(
                        "composition_request_mismatch".to_owned(),
                    ));
                };
                if !reported
                    .trim()
                    .eq_ignore_ascii_case(&request.request_digest)
                {
                    return Err(ProviderError::Rejected(
                        "composition_request_mismatch".to_owned(),
                    ));
                }
            }
        }
    }
    let failed_report = |error: &str, test_summary: Option<String>| CandidateCompositionReport {
        status: CandidateCompositionStatus::Failed,
        composed_commit_sha: None,
        tree_sha: None,
        artifact_digest: None,
        source_commits: Vec::new(),
        base_commit: None,
        verified_ancestors: Vec::new(),
        test_summary,
        conflicts: Vec::new(),
        error: Some(error.to_owned()),
    };
    let collect_test_summary = || -> Option<String> {
        for level in levels.iter().rev() {
            for key in ["test_summary", "tests_summary", "summary"] {
                if let Some(value) = level.get(key).and_then(Value::as_str) {
                    let trimmed = value.trim();
                    if !trimmed.is_empty() {
                        return Some(redact_provider_text(trimmed));
                    }
                }
            }
        }
        None
    };
    if nested_invalid {
        return Ok(Some(failed_report(
            "composition_report_invalid",
            collect_test_summary(),
        )));
    }
    let mut has_identity = false;
    for level in &levels {
        if [
            "composed_commit_sha",
            "candidate_commit_sha",
            "composed_commit",
            "tree_sha",
            "composed_tree_sha",
            "artifact_digest",
            "bundle_digest",
            "source_commits",
            "included_commits",
            "base_commit",
            "composition_base_commit",
            "verified_ancestors",
            "ancestor_commits",
        ]
        .iter()
        .any(|key| level.get(*key).is_some())
        {
            has_identity = true;
        }
    }
    let mut has_test_fields = false;
    let mut has_status_fields = false;
    let mut has_failure_flag = false;
    let mut sources: Vec<(Option<String>, Option<String>)> = Vec::with_capacity(levels.len());
    let mut errors: Vec<String> = Vec::new();
    let mut explicit_tests_true = false;
    let mut explicit_tests_false = false;
    let mut invalid_tests = false;
    let mut failure_flag = false;
    let mut malformed_fields = false;
    for level in &levels {
        for key in ["status", "conclusion"] {
            if let Some(value) = level.get(key)
                && !matches!(value, Value::Null | Value::String(_))
            {
                malformed_fields = true;
            }
        }
        for key in ["success", "ok", "failed"] {
            if let Some(value) = level.get(key)
                && !matches!(value, Value::Null | Value::Bool(_))
            {
                malformed_fields = true;
            }
        }
        let status = normalized_provider_status(level.get("status"));
        let conclusion = normalized_provider_status(level.get("conclusion"));
        if status.is_some() || conclusion.is_some() {
            has_status_fields = true;
        }
        sources.push((status, conclusion));
        if level.get("tests_passed").is_some() {
            has_test_fields = true;
        }
        if level.get("test_summary").is_some()
            || level.get("tests_summary").is_some()
            || level.get("summary").is_some()
        {
            has_test_fields = true;
        }
        if level.get("conflicts").is_some() || level.get("conflict_paths").is_some() {
            has_test_fields = true;
        }
        match level.get("tests_passed") {
            None => {}
            Some(Value::Bool(true)) => explicit_tests_true = true,
            Some(Value::Bool(false)) => explicit_tests_false = true,
            Some(_) => invalid_tests = true,
        }
        if let Some(error_value) = level.get("error") {
            match error_value {
                Value::Null => {}
                Value::String(text) => {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        errors.push(redact_provider_text(trimmed));
                        has_status_fields = true;
                    }
                }
                _ => invalid_tests = true,
            }
        }
        let level_failure = level.get("success").and_then(Value::as_bool) == Some(false)
            || level.get("ok").and_then(Value::as_bool) == Some(false)
            || level.get("failed").and_then(Value::as_bool) == Some(true);
        if level_failure {
            failure_flag = true;
            has_failure_flag = true;
        }
    }
    let has_flag_key = levels.iter().any(|level| {
        ["success", "ok", "failed"]
            .iter()
            .any(|key| level.get(*key).is_some())
    });
    if !has_identity && !has_test_fields && !has_status_fields && !has_failure_flag && !has_flag_key
    {
        return Ok(None);
    }
    if malformed_fields {
        return Ok(Some(failed_report(
            "composition_evidence_mismatch",
            collect_test_summary(),
        )));
    }
    let conflicts = match composition_conflict_evidence(&levels) {
        Ok(conflicts) => conflicts
            .into_iter()
            .map(|conflict| redact_provider_text(&conflict))
            .collect::<Vec<_>>(),
        Err(()) => {
            return Ok(Some(failed_report(
                "composition_evidence_mismatch",
                collect_test_summary(),
            )));
        }
    };
    let Ok(composed_commit_sha) = composition_scalar_evidence(
        &levels,
        &[
            "composed_commit_sha",
            "candidate_commit_sha",
            "composed_commit",
        ],
    ) else {
        return Ok(Some(failed_report(
            "composition_evidence_mismatch",
            collect_test_summary(),
        )));
    };
    let Ok(tree_sha) = composition_scalar_evidence(&levels, &["tree_sha", "composed_tree_sha"])
    else {
        return Ok(Some(failed_report(
            "composition_evidence_mismatch",
            collect_test_summary(),
        )));
    };
    let Ok(artifact_digest) =
        composition_scalar_evidence(&levels, &["artifact_digest", "bundle_digest"])
    else {
        return Ok(Some(failed_report(
            "composition_evidence_mismatch",
            collect_test_summary(),
        )));
    };
    let Ok(base_commit) =
        composition_scalar_evidence(&levels, &["base_commit", "composition_base_commit"])
    else {
        return Ok(Some(failed_report(
            "composition_evidence_mismatch",
            collect_test_summary(),
        )));
    };
    let Ok(source_commits) =
        composition_array_evidence(&levels, &["source_commits", "included_commits"])
    else {
        return Ok(Some(failed_report(
            "composition_evidence_mismatch",
            collect_test_summary(),
        )));
    };
    let Ok(verified_ancestors) =
        composition_array_evidence(&levels, &["verified_ancestors", "ancestor_commits"])
    else {
        return Ok(Some(failed_report(
            "composition_evidence_mismatch",
            collect_test_summary(),
        )));
    };
    let source_commits = source_commits.unwrap_or_default();
    let verified_ancestors = verified_ancestors.unwrap_or_default();
    let error = errors.first().cloned();
    let any_conflict = !conflicts.is_empty()
        || sources.iter().any(|(status, conclusion)| {
            status.as_deref() == Some("conflict") || conclusion.as_deref() == Some("conflict")
        });
    let any_failed = failure_flag
        || error.is_some()
        || invalid_tests
        || sources.iter().any(|(status, conclusion)| {
            status.as_deref().is_some_and(is_failed_composition_status)
                || conclusion
                    .as_deref()
                    .is_some_and(is_failed_composition_status)
                || (matches!(status.as_deref(), Some("completed" | "complete"))
                    && !matches!(conclusion.as_deref(), Some("success")))
        });
    let any_pending = sources.iter().any(|(status, conclusion)| {
        status.as_deref().is_some_and(is_pending_composition_status)
            || conclusion
                .as_deref()
                .is_some_and(is_pending_composition_status)
    });
    // Explicit test failure or conflict evidence is a terminal report even if a status field is
    // pending/missing; pending envelopes without such evidence are left for the polling adapter.
    let failed_tests = explicit_tests_false
        || invalid_tests
        || sources
            .iter()
            .any(|(status, _)| status.as_deref() == Some("tests_failed"))
        || sources.iter().any(|(status, _)| {
            matches!(status.as_deref(), Some("failure" | "failed"))
                && error
                    .as_deref()
                    .is_some_and(|text| text.to_ascii_lowercase().contains("test"))
        });
    if !any_conflict && !failed_tests && !any_failed && any_pending {
        return Ok(None);
    }
    let any_success = sources.iter().any(|(status, conclusion)| {
        matches!(status.as_deref(), Some("success" | "succeeded"))
            || (matches!(status.as_deref(), Some("completed" | "complete"))
                && matches!(conclusion.as_deref(), Some("success")))
            || matches!(conclusion.as_deref(), Some("success"))
    });
    let test_summary = collect_test_summary();
    let status = if any_conflict {
        CandidateCompositionStatus::Conflict
    } else if failed_tests {
        CandidateCompositionStatus::TestsFailed
    } else if any_failed {
        CandidateCompositionStatus::Failed
    } else if explicit_tests_true {
        if any_success {
            CandidateCompositionStatus::Succeeded
        } else {
            return Ok(Some(failed_report(
                "composition_status_missing",
                test_summary,
            )));
        }
    } else {
        // A final report without an explicit passing test confirmation must never be frozen or
        // promoted.
        CandidateCompositionStatus::TestsFailed
    };
    let error = error.or_else(|| {
        (status == CandidateCompositionStatus::TestsFailed && !explicit_tests_true)
            .then(|| "candidate_tests_not_confirmed".to_owned())
    });
    Ok(Some(CandidateCompositionReport {
        status,
        composed_commit_sha,
        tree_sha,
        artifact_digest,
        source_commits,
        base_commit,
        verified_ancestors,
        test_summary,
        conflicts,
        error,
    }))
}

fn redact_provider_text(text: &str) -> String {
    crate::audit::redact_log_message(text)
}

/// Validates a scalar deployment identity field and every supplied alias of it.
///
/// Every non-null alias must be a non-empty string and all supplied aliases must agree; any
/// malformed value or disagreement fails closed instead of silently preferring one alias.
fn strict_identity_alias(
    object: &serde_json::Map<String, Value>,
    keys: &[&str],
    case_insensitive: bool,
) -> Result<Option<String>, ProviderError> {
    let mut found: Option<String> = None;
    for key in keys {
        let Some(value) = object.get(*key) else {
            continue;
        };
        if value.is_null() {
            continue;
        }
        let Some(raw) = value
            .as_str()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            return Err(ProviderError::Rejected("invalid_identity_alias".to_owned()));
        };
        if let Some(existing) = &found {
            let same = if case_insensitive {
                existing.eq_ignore_ascii_case(raw)
            } else {
                existing == raw
            };
            if !same {
                return Err(ProviderError::Rejected(
                    "conflicting_identity_aliases".to_owned(),
                ));
            }
        } else {
            found = Some(raw.to_owned());
        }
    }
    Ok(found)
}

/// Validates every supplied run-id alias (`id`, `run_id`, `workflow_run_id`, `runId`).
fn response_run_id(body: &Value) -> Result<Option<String>, ProviderError> {
    let Some(object) = body.as_object() else {
        return Ok(None);
    };
    let mut found: Option<String> = None;
    for key in ["id", "run_id", "workflow_run_id", "runId"] {
        let Some(value) = object.get(key) else {
            continue;
        };
        if value.is_null() {
            continue;
        }
        let raw = match value {
            Value::String(text) => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    return Err(ProviderError::Rejected(
                        "invalid_run_correlation".to_owned(),
                    ));
                }
                trimmed.to_owned()
            }
            Value::Number(number) => number.to_string(),
            _ => {
                return Err(ProviderError::Rejected(
                    "invalid_run_correlation".to_owned(),
                ));
            }
        };
        if let Some(existing) = &found {
            if existing != &raw {
                return Err(ProviderError::Rejected(
                    "conflicting_run_correlation".to_owned(),
                ));
            }
        } else {
            found = Some(raw);
        }
    }
    Ok(found)
}

fn percent_decode_once(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                decoded.push(u8::try_from(high * 16 + low).unwrap_or(0));
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Fully percent-decodes a component for inspection (bounded against encoding bombs), so
/// double/triple-encoded secrets or embedded credentials cannot bypass the sanitizer.
fn percent_decode_lossy(raw: &str) -> String {
    let mut decoded = raw.to_owned();
    for _ in 0..4 {
        let next = percent_decode_once(&decoded);
        if next == decoded {
            return decoded;
        }
        decoded = next;
    }
    decoded
}

fn compact_secret_key(key: &str) -> String {
    key.trim()
        .to_ascii_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

fn is_sensitive_url_query_key(key: &str) -> bool {
    let compact = compact_secret_key(key);
    [
        "token",
        "secret",
        "password",
        "passwd",
        "credential",
        "signature",
        "authorization",
        "apikey",
        "accesskey",
        "secretkey",
        "privatekey",
        "session",
        "jwt",
        "bearer",
        "cookie",
        "auth",
    ]
    .iter()
    .any(|needle| compact.contains(needle))
        || matches!(compact.as_str(), "key" | "sig" | "pass" | "pwd")
}

fn is_exact_sensitive_path_segment(segment: &str) -> bool {
    let compact = compact_secret_key(segment);
    matches!(
        compact.as_str(),
        "token"
            | "secret"
            | "password"
            | "passwd"
            | "pass"
            | "pwd"
            | "credential"
            | "signature"
            | "sig"
            | "key"
            | "apikey"
            | "accesskey"
            | "secretkey"
            | "privatekey"
            | "session"
            | "jwt"
            | "bearer"
            | "auth"
    ) || [
        "token",
        "secret",
        "password",
        "passwd",
        "credential",
        "signature",
        "authorization",
        "apikey",
        "accesskey",
        "secretkey",
        "privatekey",
        "bearer",
        "cookie",
    ]
    .iter()
    .any(|needle| compact.contains(needle))
}

fn contains_embedded_credentials_like(value: &str) -> bool {
    let candidate = value.trim();
    let rest = if let Some((_, rest)) = candidate.split_once("://") {
        rest
    } else if let Some(rest) = candidate.strip_prefix("//") {
        rest
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    authority.contains('@')
}

fn decoded_url_component_is_safe(value: &str) -> bool {
    if value
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace() || ch == '\\')
        || looks_like_raw_secret(value)
        || contains_embedded_credentials_like(value)
    {
        return false;
    }
    if let Some(at_index) = value.find('@') {
        if value[..at_index].contains(':') {
            return false;
        }
    }
    true
}

/// Sanitizes a provider/CI returned URL before it is persisted, audited or returned by the API.
///
/// Only bounded `http(s)` URLs without embedded credentials, fragments, control characters or
/// secret-like query/path assignments are accepted; anything else becomes `None`. Percent-encoded
/// path segments and query values are decoded before inspection so encoded credentials/secrets
/// cannot bypass filtering.
#[must_use]
pub fn sanitize_provider_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 2048
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace() || ch == '\\')
        || looks_like_raw_secret(trimmed)
    {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    if parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.fragment().is_some()
    {
        return None;
    }
    for segment in parsed.path_segments().into_iter().flatten() {
        let decoded = percent_decode_lossy(segment);
        if !decoded_url_component_is_safe(&decoded) || is_exact_sensitive_path_segment(&decoded) {
            return None;
        }
    }
    // Inspect decoded query pairs so percent-encoded/case/punctuation secret keys or values cannot
    // bypass filtering.
    for (key, value) in parsed.query_pairs() {
        let decoded_key = percent_decode_lossy(&key);
        let decoded_value = percent_decode_lossy(&value);
        if is_sensitive_url_query_key(&decoded_key)
            || looks_like_raw_secret(&decoded_key)
            || !decoded_url_component_is_safe(&decoded_key)
            || !decoded_url_component_is_safe(&decoded_value)
            || looks_like_raw_secret(&decoded_value)
            || looks_like_raw_secret(&format!("{decoded_key}={decoded_value}"))
            || looks_like_raw_secret(&format!(
                "{}={decoded_value}",
                compact_secret_key(&decoded_key)
            ))
        {
            return None;
        }
    }
    // Persist the parser-normalized form (never the raw provider string) to avoid parser
    // differentials between URL parsing and downstream link rendering.
    Some(parsed.to_string())
}

/// Validates that a persisted provider handle belongs to the exact dispatch request.
///
/// Confirmation is only meaningful for the handle returned when *this* deployment was
/// dispatched: a handle from another deployment/environment/commit/provider (or an un-dispatched
/// `{}` queued handle) is rejected.
fn validate_dispatch_handle(
    request: &ProviderDeploymentRequest,
    handle: &Value,
    expected_provider: &str,
) -> Result<(), ProviderError> {
    let mismatch = || ProviderError::Rejected("dispatch_handle_mismatch".to_owned());
    let object = handle.as_object().ok_or_else(mismatch)?;
    if object.get("dispatched").and_then(Value::as_bool) != Some(true) {
        return Err(mismatch());
    }
    if object.get("provider").and_then(Value::as_str) != Some(expected_provider) {
        return Err(mismatch());
    }
    let deployment_id = request.deployment_id.to_string();
    if object.get("deployment_id").and_then(Value::as_str) != Some(deployment_id.as_str()) {
        return Err(mismatch());
    }
    let environment_id = request.environment_id.to_string();
    if object.get("environment_id").and_then(Value::as_str) != Some(environment_id.as_str()) {
        return Err(mismatch());
    }
    if !object
        .get("commit_sha")
        .and_then(Value::as_str)
        .is_some_and(|sha| sha.trim().eq_ignore_ascii_case(&request.commit_sha))
    {
        return Err(mismatch());
    }
    if object.get("version_tag").and_then(Value::as_str) != request.version_tag.as_deref() {
        return Err(mismatch());
    }
    if let Some(expected_image) = request.image_tag()
        && object.get("image_tag").and_then(Value::as_str) != Some(expected_image.as_str())
    {
        return Err(mismatch());
    }
    if object
        .get("run_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .is_none_or(str::is_empty)
    {
        return Err(mismatch());
    }
    Ok(())
}

/// Validates that a persisted Gitea dispatch handle still targets the exact destination
/// (base URL, repository, workflow, ref) configured today before any authenticated poll/cancel
/// request is sent. A provider config change after dispatch therefore fails closed instead of
/// forwarding the owner secret to a different host/repository.
fn gitea_run_status_url(base: &str, repository: &str, run_id: &str) -> String {
    format!("{base}/api/v1/repos/{repository}/actions/runs/{run_id}")
}

fn gitea_handle_run_id(handle: &Value) -> Result<String, ProviderError> {
    handle
        .get("run_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| {
            !value.is_empty()
                && value
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
        })
        .map(str::to_owned)
        .ok_or_else(|| ProviderError::Rejected("missing_run_correlation".to_owned()))
}

/// Validates that a persisted Gitea dispatch handle still targets the exact destination
/// (base URL, repository, workflow, ref) configured today before any authenticated poll/cancel
/// request is sent. A provider config change after dispatch therefore fails closed instead of
/// forwarding the owner secret to a different host/repository.
///
/// Status polling always follows the exact dispatched run through the run-specific Gitea Actions
/// endpoint (`.../actions/runs/{run_id}`), never a "latest workflow runs" window. The persisted
/// handle's `status_url` must be that exact run URL when present.
fn validate_gitea_handle_destination(
    request: &ProviderDeploymentRequest,
    handle: &Value,
) -> Result<(String, String, String), ProviderError> {
    let base = gitea_base_url(request)?;
    let repository = gitea_repository(request)?;
    let workflow = gitea_workflow(request);
    let expected_ref = gitea_ref(request);
    let binding_mismatch = || ProviderError::Rejected("dispatch_handle_mismatch".to_owned());
    if handle.get("base_url").and_then(Value::as_str) != Some(base.as_str())
        || handle.get("repository").and_then(Value::as_str) != Some(repository.as_str())
        || handle.get("workflow").and_then(Value::as_str) != Some(workflow.as_str())
        || handle.get("ref").and_then(Value::as_str) != Some(expected_ref.as_str())
    {
        return Err(binding_mismatch());
    }
    if let Some(url) = handle.get("status_url") {
        if !url.is_null() {
            let Some(url) = url.as_str() else {
                return Err(binding_mismatch());
            };
            let validated = validate_http_url(url, "status_url")?;
            let expected = gitea_handle_run_id(handle)
                .ok()
                .map(|run_id| gitea_run_status_url(&base, &repository, &run_id));
            if expected.as_deref() != Some(validated.as_str()) {
                return Err(ProviderError::InvalidConfig("status_url"));
            }
        }
    }
    Ok((base, repository, workflow))
}

fn optional_handle_url(handle: &Value, key: &'static str) -> Result<Option<String>, ProviderError> {
    match handle.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) => validate_http_url(raw, key).map(Some),
        Some(_) => Err(ProviderError::Rejected(
            "dispatch_handle_mismatch".to_owned(),
        )),
    }
}

/// Validates that a persisted generic webhook handle still targets the configured dispatch,
/// status and cancel destinations. Prevents signed cancel requests/signatures or status calls from
/// being sent to a destination that differs from the actual dispatch after a config change.
fn validate_webhook_handle_destination(
    request: &ProviderDeploymentRequest,
    handle: &Value,
) -> Result<(String, Option<String>), ProviderError> {
    let mismatch = || ProviderError::Rejected("dispatch_handle_mismatch".to_owned());
    let expected_webhook = config_url_alias_field(
        &request.provider_config,
        &["webhook_url", "url"],
        "webhook_url",
    )?
    .ok_or(ProviderError::InvalidConfig("webhook_url"))?;
    let expected_status =
        config_url_alias_field(&request.provider_config, &["status_url"], "status_url")?
            .ok_or(ProviderError::InvalidConfig("status_url"))?;
    let expected_cancel =
        config_url_alias_field(&request.provider_config, &["cancel_url"], "cancel_url")?;
    let handle_webhook = optional_handle_url(handle, "webhook_url")?.ok_or_else(mismatch)?;
    if handle_webhook != expected_webhook
        || optional_handle_url(handle, "status_url")?.as_deref() != Some(expected_status.as_str())
        || optional_handle_url(handle, "cancel_url")? != expected_cancel
    {
        return Err(mismatch());
    }
    Ok((expected_status, expected_cancel))
}

/// Returns true only when a persisted dispatch handle still targets the provider destination
/// configured on the environment today (`base_url`/`repository`/`workflow`/`ref` for Gitea
/// Actions or `webhook_url`/`url`/`status_url`/`cancel_url` for generic webhooks).
///
/// Used to bind "currently deployed" evidence to the configured destination across environment
/// edits without resolving any secret: a deployment confirmed against an old destination must not
/// be projected as live for a reconfigured environment.
#[must_use]
pub fn provider_handle_matches_configuration(
    provider_config: &Value,
    source_ref: Option<&str>,
    handle: &Value,
) -> bool {
    let Some(expected_provider) = provider_config
        .get("provider")
        .and_then(Value::as_str)
        .and_then(canonical_provider_name)
    else {
        return false;
    };
    if handle.get("provider").and_then(Value::as_str) != Some(expected_provider) {
        return false;
    }
    match expected_provider {
        "gitea_actions" | "generic_webhook" => {
            let request = ProviderDeploymentRequest {
                deployment_id: uuid::Uuid::nil(),
                environment_id: uuid::Uuid::nil(),
                project_id: uuid::Uuid::nil(),
                project_slug: String::new(),
                environment_slug: String::new(),
                environment_kind: EnvironmentKind::Alpha,
                source_type: DeploymentSourceType::Commit,
                source_ref: source_ref.map(str::to_owned),
                commit_sha: "0".repeat(40),
                version_tag: None,
                provider_config: provider_config.clone(),
                candidate_facts: None,
                secret_bindings: Vec::new(),
            };
            if expected_provider == "gitea_actions" {
                validate_gitea_handle_destination(&request, handle).is_ok()
            } else {
                validate_webhook_handle_destination(&request, handle).is_ok()
            }
        }
        "fake" => true,
        _ => false,
    }
}

fn response_run_url(body: &Value, location: Option<&str>) -> Option<String> {
    location.and_then(sanitize_provider_url).or_else(|| {
        body.get("html_url")
            .or_else(|| body.get("run_url"))
            .or_else(|| body.get("url"))
            .and_then(Value::as_str)
            .and_then(sanitize_provider_url)
    })
}

fn status_matches_dispatch_commit(
    status: &Value,
    request: &ProviderDeploymentRequest,
) -> Result<bool, ProviderError> {
    let Some(object) = status.as_object() else {
        return Ok(false);
    };
    let commit = strict_identity_alias(
        object,
        &["head_sha", "commit_sha", "head_commit", "sha"],
        true,
    )?;
    Ok(commit.is_some_and(|sha| sha.eq_ignore_ascii_case(&request.commit_sha)))
}

/// Selects the status payload that belongs to the exact dispatched provider run.
///
/// A status response is only usable when the persisted dispatch handle carries a run identifier
/// and the payload echoes that identifier together with the exact deployed commit. Missing run
/// correlation fails closed; an older same-commit run or a mismatched commit is never selected.
fn select_run_from_status(
    body: &Value,
    request: &ProviderDeploymentRequest,
    handle: &Value,
) -> Result<Option<Value>, ProviderError> {
    let expected_run_id = handle
        .get("run_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ProviderError::Rejected("missing_run_correlation".to_owned()))?;
    let list = body
        .get("workflow_runs")
        .or_else(|| body.get("items").filter(|value| value.is_array()))
        .or_else(|| body.get("runs").filter(|value| value.is_array()))
        .and_then(Value::as_array);
    if let Some(list) = list {
        let mut any_id = false;
        let mut selected: Option<&Value> = None;
        for run in list {
            let Some(run_id) = response_run_id(run)? else {
                continue;
            };
            any_id = true;
            if run_id == expected_run_id && selected.is_none() {
                selected = Some(run);
            }
        }
        if !any_id {
            return Err(ProviderError::Rejected(
                "missing_run_correlation".to_owned(),
            ));
        }
        let Some(found) = selected else {
            return Ok(None);
        };
        if !status_matches_dispatch_commit(found, request)? {
            return Ok(None);
        }
        return Ok(Some(found.clone()));
    }
    let Some(actual) = response_run_id(body)? else {
        return Err(ProviderError::Rejected(
            "missing_run_correlation".to_owned(),
        ));
    };
    if actual != expected_run_id || !status_matches_dispatch_commit(body, request)? {
        return Ok(None);
    }
    Ok(Some(body.clone()))
}

fn parse_status_report(
    request: &ProviderDeploymentRequest,
    status: &Value,
) -> Result<ProviderStatusReport, ProviderError> {
    validate_provider_request(request)?;
    let object = status
        .as_object()
        .ok_or(ProviderError::InvalidConfig("status"))?;
    let raw_status = match object.get("status") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(value)) => value.trim().to_ascii_lowercase(),
        Some(_) => "__invalid__".to_owned(),
    };
    let conclusion = match object.get("conclusion") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => {
            let trimmed = value.trim().to_ascii_lowercase();
            (!trimmed.is_empty()).then_some(trimmed)
        }
        Some(_) => Some("__invalid__".to_owned()),
    };
    let external_run_url = object
        .get("html_url")
        .or_else(|| object.get("run_url"))
        .and_then(Value::as_str)
        .and_then(sanitize_provider_url);
    let run_id = response_run_id(status)?;
    let commit = strict_identity_alias(
        object,
        &["head_sha", "commit_sha", "head_commit", "sha"],
        true,
    )?
    .map(|value| value.to_ascii_lowercase());
    let version = strict_identity_alias(object, &["version_tag", "tag"], false)?;
    let image_tag = strict_identity_alias(object, &["image_tag"], false)?;
    let artifact_digest =
        strict_identity_alias(object, &["artifact_digest", "bundle_digest"], true)?;
    let failed_early = |error_code: &'static str| ProviderStatusReport {
        status: ProviderReportedStatus::Failed,
        commit_sha: commit.clone(),
        version_tag: version.clone(),
        image_tag: image_tag.clone(),
        artifact_digest: artifact_digest.clone(),
        external_run_url: external_run_url.clone(),
        run_id: run_id.clone(),
        error: Some(error_code.to_owned()),
    };

    // Contradictory status evidence must fail closed instead of letting one success-looking field
    // override failure/cancel/pending/error flags (or vice versa). Every supplied status/conclusion
    // token and boolean/error flag is validated and classified before any success can be reported.
    let mut contradictory_evidence =
        raw_status == "__invalid__" || conclusion.as_deref() == Some("__invalid__");
    let mut flag_cancelled = false;
    let mut flag_not_cancelled = false;
    for key in ["cancelled", "canceled"] {
        match object.get(key) {
            None | Some(Value::Null) => {}
            Some(Value::Bool(true)) => flag_cancelled = true,
            Some(Value::Bool(false)) => flag_not_cancelled = true,
            Some(_) => contradictory_evidence = true,
        }
    }
    let mut flag_failed = false;
    let mut flag_not_failed = false;
    for key in ["failed", "failure"] {
        match object.get(key) {
            None | Some(Value::Null) => {}
            Some(Value::Bool(true)) => flag_failed = true,
            Some(Value::Bool(false)) => flag_not_failed = true,
            Some(_) => contradictory_evidence = true,
        }
    }
    let mut flag_success = false;
    let mut flag_not_success = false;
    for key in ["success", "succeeded"] {
        match object.get(key) {
            None | Some(Value::Null) => {}
            Some(Value::Bool(false)) => flag_not_success = true,
            Some(Value::Bool(true)) => flag_success = true,
            Some(_) => contradictory_evidence = true,
        }
    }
    // `ok: true` is commonly an HTTP-envelope acknowledgement, not deployment success; `ok: false`
    // still conflicts with a success claim.
    match object.get("ok") {
        None | Some(Value::Null | Value::Bool(true)) => {}
        Some(Value::Bool(false)) => flag_not_success = true,
        Some(_) => contradictory_evidence = true,
    }
    let error_reported = match object.get("error") {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) if text.trim().is_empty() => false,
        Some(_) => true,
    };
    let pending_status = matches!(raw_status.as_str(), "queued" | "waiting" | "pending");
    let running_status = matches!(raw_status.as_str(), "running" | "in_progress");
    let completed_status = matches!(raw_status.as_str(), "completed" | "complete");
    let success_status = matches!(raw_status.as_str(), "success" | "succeeded");
    let cancelled_status = matches!(raw_status.as_str(), "cancelled" | "canceled");
    let failed_status = matches!(
        raw_status.as_str(),
        "failure"
            | "failed"
            | "timed_out"
            | "error"
            | "startup_failure"
            | "skipped"
            | "neutral"
            | "action_required"
            | "stale"
    );
    let pending_conclusion = matches!(
        conclusion.as_deref(),
        Some("queued" | "waiting" | "pending" | "running" | "in_progress")
    );
    let success_conclusion = matches!(conclusion.as_deref(), Some("success" | "succeeded"));
    let cancelled_conclusion = matches!(conclusion.as_deref(), Some("cancelled" | "canceled"));
    let failed_conclusion = matches!(
        conclusion.as_deref(),
        Some(
            "failure"
                | "failed"
                | "timed_out"
                | "error"
                | "startup_failure"
                | "skipped"
                | "neutral"
                | "action_required"
                | "stale"
        )
    );
    let known_status = raw_status.is_empty()
        || pending_status
        || running_status
        || completed_status
        || success_status
        || cancelled_status
        || failed_status;
    let known_conclusion = conclusion.is_none()
        || pending_conclusion
        || success_conclusion
        || cancelled_conclusion
        || failed_conclusion;
    let success_signal = success_status || success_conclusion || flag_success;
    let pending_signal = pending_status || running_status || pending_conclusion;
    let failure_signal = failed_status || failed_conclusion || flag_failed || error_reported;
    let cancelled_signal = cancelled_status || cancelled_conclusion || flag_cancelled;
    let class_count = usize::from(success_signal)
        + usize::from(pending_signal)
        + usize::from(failure_signal)
        + usize::from(cancelled_signal);
    if contradictory_evidence
        || !known_status
        || !known_conclusion
        || class_count > 1
        || (success_signal && flag_not_success)
        || (failure_signal && flag_not_failed)
        || (cancelled_signal && flag_not_cancelled)
        || (completed_status && pending_signal)
    {
        return Ok(failed_early("contradictory_provider_evidence"));
    }
    if cancelled_signal {
        return Ok(ProviderStatusReport {
            status: ProviderReportedStatus::Cancelled,
            commit_sha: commit,
            version_tag: version,
            image_tag: image_tag.clone(),
            artifact_digest: artifact_digest.clone(),
            external_run_url,
            run_id: run_id.clone(),
            error: Some("provider_cancelled".to_owned()),
        });
    }
    // Every terminal non-success provider/CI conclusion maps to a durable terminal deployment
    // state (`failed`), never to an indefinitely `building` deployment that would block later
    // dispatches. This covers Gitea Actions conclusions such as failure, timed_out,
    // startup_failure, skipped, neutral, action_required and stale.
    if failure_signal {
        return Ok(ProviderStatusReport {
            status: ProviderReportedStatus::Failed,
            commit_sha: commit,
            version_tag: version,
            image_tag: image_tag.clone(),
            artifact_digest: artifact_digest.clone(),
            external_run_url,
            run_id: run_id.clone(),
            error: Some("provider_failed".to_owned()),
        });
    }
    if completed_status && !success_signal {
        return Ok(ProviderStatusReport {
            status: ProviderReportedStatus::Failed,
            commit_sha: commit,
            version_tag: version,
            image_tag: image_tag.clone(),
            artifact_digest: artifact_digest.clone(),
            external_run_url,
            run_id: run_id.clone(),
            error: Some("provider_conclusion_not_success".to_owned()),
        });
    }
    if pending_signal {
        let status = if pending_status || matches!(raw_status.as_str(), "queued" | "waiting") {
            ProviderReportedStatus::Pending
        } else if running_status {
            ProviderReportedStatus::Building
        } else if pending_conclusion {
            ProviderReportedStatus::Pending
        } else {
            ProviderReportedStatus::Building
        };
        return Ok(ProviderStatusReport {
            status,
            commit_sha: commit,
            version_tag: version,
            image_tag: image_tag.clone(),
            artifact_digest: artifact_digest.clone(),
            external_run_url,
            run_id: run_id.clone(),
            error: None,
        });
    }
    if !success_signal {
        return Ok(ProviderStatusReport {
            status: ProviderReportedStatus::Building,
            commit_sha: commit,
            version_tag: version,
            image_tag: image_tag.clone(),
            artifact_digest: artifact_digest.clone(),
            external_run_url,
            run_id: run_id.clone(),
            error: None,
        });
    }
    // Success claims require exact commit and (when configured) exact version/tag confirmation.
    let Some(commit_sha) = commit else {
        return Ok(ProviderStatusReport {
            status: ProviderReportedStatus::Failed,
            commit_sha: None,
            version_tag: version,
            image_tag: image_tag.clone(),
            artifact_digest: artifact_digest.clone(),
            external_run_url,
            run_id: run_id.clone(),
            error: Some("missing_commit_confirmation".to_owned()),
        });
    };
    if !is_full_commit_sha(&commit_sha) || !commit_sha.eq_ignore_ascii_case(&request.commit_sha) {
        return Ok(ProviderStatusReport {
            status: ProviderReportedStatus::Failed,
            commit_sha: Some(commit_sha),
            version_tag: version,
            image_tag: image_tag.clone(),
            artifact_digest: artifact_digest.clone(),
            external_run_url,
            run_id: run_id.clone(),
            error: Some("commit_confirmation_mismatch".to_owned()),
        });
    }
    if let Some(expected_version) = request.version_tag.as_deref() {
        let Some(reported_version) = version.as_deref() else {
            return Ok(ProviderStatusReport {
                status: ProviderReportedStatus::Failed,
                commit_sha: Some(commit_sha),
                version_tag: None,
                image_tag: image_tag.clone(),
                artifact_digest: artifact_digest.clone(),
                external_run_url,
                run_id: run_id.clone(),
                error: Some("missing_tag_confirmation".to_owned()),
            });
        };
        if reported_version != expected_version {
            return Ok(ProviderStatusReport {
                status: ProviderReportedStatus::Failed,
                commit_sha: Some(commit_sha),
                version_tag: Some(reported_version.to_owned()),
                image_tag: image_tag.clone(),
                artifact_digest: artifact_digest.clone(),
                external_run_url,
                run_id: run_id.clone(),
                error: Some("tag_confirmation_mismatch".to_owned()),
            });
        }
    }
    if let Some(expected_image) = request.image_tag() {
        let Some(reported_image) = image_tag.as_deref() else {
            return Ok(ProviderStatusReport {
                status: ProviderReportedStatus::Failed,
                commit_sha: Some(commit_sha),
                version_tag: version,
                image_tag: image_tag.clone(),
                artifact_digest: artifact_digest.clone(),
                external_run_url,
                run_id: run_id.clone(),
                error: Some("missing_image_tag_confirmation".to_owned()),
            });
        };
        if reported_image != expected_image {
            return Ok(ProviderStatusReport {
                status: ProviderReportedStatus::Failed,
                commit_sha: Some(commit_sha),
                version_tag: version,
                image_tag: image_tag.clone(),
                artifact_digest: artifact_digest.clone(),
                external_run_url,
                run_id: run_id.clone(),
                error: Some("image_tag_mismatch".to_owned()),
            });
        }
    }
    if let Some(facts) = &request.candidate_facts {
        let Some(expected_digest) = facts.artifact_digest.as_deref() else {
            return Err(ProviderError::Rejected(
                "candidate_identity_missing".to_owned(),
            ));
        };
        let Some(reported_digest) = artifact_digest.as_deref() else {
            return Ok(ProviderStatusReport {
                status: ProviderReportedStatus::Failed,
                commit_sha: Some(commit_sha),
                version_tag: version,
                image_tag: image_tag.clone(),
                artifact_digest: None,
                external_run_url,
                run_id: run_id.clone(),
                error: Some("missing_artifact_digest_confirmation".to_owned()),
            });
        };
        if reported_digest != expected_digest {
            return Ok(ProviderStatusReport {
                status: ProviderReportedStatus::Failed,
                commit_sha: Some(commit_sha),
                version_tag: version,
                image_tag: image_tag.clone(),
                artifact_digest: Some(reported_digest.to_owned()),
                external_run_url,
                run_id: run_id.clone(),
                error: Some("artifact_digest_mismatch".to_owned()),
            });
        }
    }
    Ok(ProviderStatusReport {
        status: ProviderReportedStatus::Succeeded,
        commit_sha: Some(commit_sha),
        version_tag: version,
        image_tag: image_tag.clone(),
        artifact_digest: artifact_digest.clone(),
        external_run_url,
        run_id: run_id.clone(),
        error: None,
    })
}

/// Outcome of parsing a provider cancellation response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CancelConfirmation {
    /// Provider confirmed the cancellation.
    Confirmed,
    /// Provider accepted/acknowledged the request but cancellation is still pending.
    Pending,
    /// Provider explicitly rejected or negatively reported the cancellation.
    Rejected,
}

/// Token classification for one cancellation response field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CancelToken {
    Confirmed,
    Pending,
    Negative,
    /// Terminal status whose meaning depends on an accompanying conclusion/token.
    Neutral,
    Unknown,
}

fn classify_cancel_token(raw: &str) -> CancelToken {
    let normalized = raw.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return CancelToken::Unknown;
    }
    if matches!(
        normalized.as_str(),
        "cancelled" | "canceled" | "confirmed" | "true" | "yes" | "ok"
    ) {
        return CancelToken::Confirmed;
    }
    if matches!(
        normalized.as_str(),
        "pending"
            | "queued"
            | "waiting"
            | "running"
            | "in_progress"
            | "in-progress"
            | "building"
            | "deploying"
            | "requested"
            | "accepted"
            | "acknowledged"
    ) {
        return CancelToken::Pending;
    }
    if matches!(
        normalized.as_str(),
        "failed"
            | "failure"
            | "error"
            | "rejected"
            | "denied"
            | "timed_out"
            | "startup_failure"
            | "skipped"
            | "neutral"
            | "action_required"
            | "stale"
            | "success"
            | "succeeded"
            | "false"
            | "no"
    ) {
        return CancelToken::Negative;
    }
    if matches!(normalized.as_str(), "completed" | "complete") {
        return CancelToken::Neutral;
    }
    CancelToken::Unknown
}

/// Verifies that a cancellation response cannot refer to another provider run/deployment/target.
///
/// A cancel acknowledgement that echoes a different run id, commit, version/tag, image tag,
/// deployment/environment/project id or provider identity fails closed instead of cancelling the
/// active deployment. Fields absent from the response are left to the adapter's dispatch handle.
fn validate_cancel_response_identity(
    request: &ProviderDeploymentRequest,
    handle: &Value,
    expected_provider: &str,
    body: &Value,
) -> Result<(), ProviderError> {
    let mismatch = || ProviderError::Rejected("provider_cancel_identity_mismatch".to_owned());
    let Some(object) = body.as_object() else {
        return Ok(());
    };
    if let Some(value) = object.get("provider")
        && !value.is_null()
    {
        let Some(provider) = value.as_str() else {
            return Err(mismatch());
        };
        if !provider.trim().eq_ignore_ascii_case(expected_provider) {
            return Err(mismatch());
        }
    }
    let expected_run_id = handle
        .get("run_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(mismatch)?;
    for key in ["id", "run_id", "runId", "workflow_run_id"] {
        let Some(value) = object.get(key) else {
            continue;
        };
        if value.is_null() {
            continue;
        }
        let actual = match value {
            Value::String(text) => text.trim().to_owned(),
            Value::Number(number) => number.to_string(),
            _ => return Err(mismatch()),
        };
        if actual.is_empty() || actual != expected_run_id {
            return Err(mismatch());
        }
    }
    for (key, expected) in [
        ("deployment_id", request.deployment_id.to_string()),
        ("environment_id", request.environment_id.to_string()),
        ("project_id", request.project_id.to_string()),
    ] {
        let Some(value) = object.get(key) else {
            continue;
        };
        if value.is_null() {
            continue;
        }
        let Some(actual) = value.as_str() else {
            return Err(mismatch());
        };
        if !actual.trim().eq_ignore_ascii_case(&expected) {
            return Err(mismatch());
        }
    }
    for key in ["head_sha", "commit_sha", "head_commit", "sha"] {
        let Some(value) = object.get(key) else {
            continue;
        };
        if value.is_null() {
            continue;
        }
        let Some(actual) = value.as_str() else {
            return Err(mismatch());
        };
        if !actual.trim().eq_ignore_ascii_case(&request.commit_sha) {
            return Err(mismatch());
        }
    }
    for key in ["version_tag", "tag"] {
        let Some(value) = object.get(key) else {
            continue;
        };
        if value.is_null() {
            if request.version_tag.is_some() {
                return Err(mismatch());
            }
            continue;
        }
        let Some(actual) = value.as_str() else {
            return Err(mismatch());
        };
        if request.version_tag.as_deref() != Some(actual.trim()) {
            return Err(mismatch());
        }
    }
    let expected_image = request.image_tag();
    if let Some(value) = object.get("image_tag") {
        if value.is_null() {
            if expected_image.is_some() {
                return Err(mismatch());
            }
        } else {
            let Some(actual) = value.as_str() else {
                return Err(mismatch());
            };
            if expected_image.as_deref() != Some(actual.trim()) {
                return Err(mismatch());
            }
        }
    }
    Ok(())
}

/// Parses a provider cancellation response fail-closed.
///
/// Only an unambiguous explicit confirmation (or a 2xx empty/No-Content acknowledgement) confirms
/// cancellation. Negative responses (errors, `cancelled: false`, failed/rejected statuses) are
/// rejected, pending/queued/running responses keep the cancellation unconfirmed, and contradictory
/// fields (for example `cancelled: true` with `status: "running"`, or `status: "cancelled"` with
/// `cancelled: false`) fail closed instead of terminating the deployment. Provider identity echoes
/// are verified against the exact dispatch handle/request before this parser accepts any payload.
fn parse_cancel_confirmation(
    http_status: u16,
    body: &Value,
) -> Result<CancelConfirmation, ProviderError> {
    if !(200..300).contains(&http_status) {
        return Err(ProviderError::Rejected(format!(
            "http_status_{http_status}"
        )));
    }
    let empty_ack = || {
        if http_status == 202 {
            CancelConfirmation::Pending
        } else {
            CancelConfirmation::Confirmed
        }
    };
    let Value::Object(object) = body else {
        return Ok(match body {
            Value::Null => empty_ack(),
            Value::Bool(true) => CancelConfirmation::Confirmed,
            Value::String(text) => match classify_cancel_token(text) {
                CancelToken::Confirmed => CancelConfirmation::Confirmed,
                CancelToken::Pending => CancelConfirmation::Pending,
                CancelToken::Negative | CancelToken::Neutral | CancelToken::Unknown => {
                    CancelConfirmation::Rejected
                }
            },
            _ => CancelConfirmation::Rejected,
        });
    };
    if object.is_empty() {
        return Ok(empty_ack());
    }
    let mut confirmed = false;
    let mut pending = false;
    let mut negative = false;
    let mut explicit_false = false;
    let mut unknown_status = false;
    if object.get("error").is_some_and(|value| match value {
        Value::Null => false,
        Value::String(text) => !text.trim().is_empty(),
        _ => true,
    }) || object.get("rejected").and_then(Value::as_bool) == Some(true)
        || object.get("ok").and_then(Value::as_bool) == Some(false)
        || object.get("success").and_then(Value::as_bool) == Some(false)
    {
        negative = true;
    }
    for key in ["cancelled", "canceled", "cancel_requested"] {
        let Some(value) = object.get(key) else {
            continue;
        };
        match value {
            Value::Null => {}
            Value::Bool(true) => confirmed = true,
            Value::Bool(false) => explicit_false = true,
            Value::String(text) => match classify_cancel_token(text) {
                CancelToken::Confirmed => confirmed = true,
                CancelToken::Pending => pending = true,
                CancelToken::Negative => negative = true,
                CancelToken::Neutral => {}
                CancelToken::Unknown => {
                    if !text.trim().is_empty() {
                        unknown_status = true;
                    }
                }
            },
            _ => negative = true,
        }
    }
    for key in ["status", "state", "conclusion"] {
        let Some(value) = object.get(key) else {
            continue;
        };
        match value {
            Value::Null => {}
            Value::String(text) => match classify_cancel_token(text) {
                CancelToken::Confirmed => confirmed = true,
                CancelToken::Pending => pending = true,
                CancelToken::Negative => negative = true,
                CancelToken::Neutral => {}
                CancelToken::Unknown => {
                    if !text.trim().is_empty() {
                        unknown_status = true;
                    }
                }
            },
            _ => negative = true,
        }
    }
    if negative || unknown_status {
        return Ok(CancelConfirmation::Rejected);
    }
    if confirmed {
        if pending || explicit_false {
            // Contradictory confirmation fields must never terminate an active deployment.
            return Ok(CancelConfirmation::Rejected);
        }
        return Ok(CancelConfirmation::Confirmed);
    }
    if pending {
        // `cancelled: false` plus a live pending status is a consistent "not yet cancelled".
        return Ok(CancelConfirmation::Pending);
    }
    if explicit_false {
        return Ok(CancelConfirmation::Rejected);
    }
    Ok(CancelConfirmation::Rejected)
}

/// Gitea Actions provider adapter (`workflow_dispatch` + status API with exact commit/tag match).
#[derive(Clone, Default)]
pub struct GiteaActionsProvider {
    transport: Option<Arc<dyn ProviderHttpTransport>>,
    secrets: Option<Arc<dyn ProviderSecretResolver>>,
}

impl std::fmt::Debug for GiteaActionsProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GiteaActionsProvider")
            .field("has_transport", &self.transport.is_some())
            .field("has_secrets", &self.secrets.is_some())
            .finish()
    }
}

impl GiteaActionsProvider {
    /// Creates an adapter with an optional transport and secret resolver.
    #[must_use]
    pub fn new(
        transport: Option<Arc<dyn ProviderHttpTransport>>,
        secrets: Option<Arc<dyn ProviderSecretResolver>>,
    ) -> Self {
        Self { transport, secrets }
    }

    /// Builds the signed HTTP dispatch template without sending it.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError`] when configuration/secret is unavailable.
    pub fn build_dispatch(
        &self,
        request: &ProviderDeploymentRequest,
    ) -> Result<HttpRequestTemplate, ProviderError> {
        build_gitea_dispatch_request(request, self.secrets.as_deref())
    }

    /// Parses a Gitea Actions run status JSON object, enforcing exact commit/tag confirmation.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::InvalidConfig`] when the JSON shape is not a status object.
    pub fn parse_status(
        request: &ProviderDeploymentRequest,
        status: &Value,
    ) -> Result<ProviderStatusReport, ProviderError> {
        parse_status_report(request, status)
    }

    fn status_url(
        request: &ProviderDeploymentRequest,
        handle: &Value,
    ) -> Result<String, ProviderError> {
        let (base, repository, _workflow) = validate_gitea_handle_destination(request, handle)?;
        let run_id = gitea_handle_run_id(handle)?;
        Ok(gitea_run_status_url(&base, &repository, &run_id))
    }

    fn auth_headers(
        &self,
        request: &ProviderDeploymentRequest,
    ) -> Result<BTreeMap<String, String>, ProviderError> {
        let secret = resolve_required_secret(request, self.secrets.as_deref())?;
        let mut headers = BTreeMap::new();
        headers.insert("Accept".to_owned(), "application/json".to_owned());
        headers.insert("Authorization".to_owned(), format!("token {secret}"));
        Ok(headers)
    }

    async fn trigger_async(
        &self,
        request: &ProviderDeploymentRequest,
    ) -> Result<ProviderDispatch, ProviderError> {
        validate_provider_request(request)?;
        let transport = self
            .transport
            .as_ref()
            .ok_or(ProviderError::InvalidConfig("transport"))?;
        let base = gitea_base_url(request)?;
        let repository = gitea_repository(request)?;
        let workflow = gitea_workflow(request);
        if workflow.contains("..") || workflow.starts_with('/') {
            return Err(ProviderError::InvalidConfig("workflow"));
        }
        let http = self.build_dispatch(request)?;
        let response = transport.send(&http).await?;
        ensure_provider_http_success(response.status)?;
        let run_id = response_run_id(&response.body)?
            .ok_or_else(|| ProviderError::Rejected("missing_run_correlation".to_owned()))?;
        let external_run_url = response_run_url(&response.body, response.location.as_deref())
            .or(gitea_external_run_url(request)?);
        let handle = json!({
            "provider": "gitea_actions",
            "deployment_id": request.deployment_id.to_string(),
            "environment_id": request.environment_id.to_string(),
            "workflow": workflow,
            "ref": gitea_ref(request),
            "base_url": base,
            "repository": repository,
            "commit_sha": request.commit_sha,
            "version_tag": request.version_tag,
            "image_tag": request.image_tag(),
            "artifact_digest": request.approved_artifact_digest(),
            "status_url": gitea_run_status_url(&base, &repository, &run_id),
            "dispatch_event": "workflow_dispatch",
            "dispatched": true,
            "run_id": run_id,
        });
        Ok(ProviderDispatch {
            external_run_url,
            handle,
            provider_status: "building".to_owned(),
        })
    }

    async fn compose_candidate_async(
        &self,
        request: &ProviderCandidateCompositionRequest,
    ) -> Result<CandidateCompositionReport, ProviderError> {
        let transport = self
            .transport
            .as_ref()
            .ok_or(ProviderError::InvalidConfig("transport"))?;
        let http = build_gitea_candidate_compose_request(request, self.secrets.as_deref())?;
        let response = transport.send(&http).await?;
        ensure_provider_http_success(response.status)?;
        if let Some(report) = parse_candidate_composition_body(&response.body, request)? {
            return Ok(report);
        }
        let run_id = response_run_id(&response.body)?
            .ok_or_else(|| ProviderError::Rejected("missing_run_correlation".to_owned()))?;
        let config = &request.provider_config;
        let base = config_url_alias_field(config, &["base_url", "gitea_url"], "base_url")?
            .ok_or(ProviderError::InvalidConfig("base_url"))?;
        let repository = config_str_value(config, "repository")
            .ok_or(ProviderError::InvalidConfig("repository"))?;
        let workflow = gitea_candidate_workflow(config);
        if workflow.is_empty() || workflow.contains("..") || workflow.starts_with('/') {
            return Err(ProviderError::InvalidConfig("candidate_workflow"));
        }
        let run_status_url = gitea_run_status_url(&base, repository, &run_id);
        let secret = resolve_required_secret_for_config(
            request.project_id,
            config,
            &request.secret_bindings,
            self.secrets.as_deref(),
        )?;
        let mut headers = BTreeMap::new();
        headers.insert("Accept".to_owned(), "application/json".to_owned());
        headers.insert("Authorization".to_owned(), format!("token {secret}"));
        for attempt in 0..GITEA_COMPOSE_MAX_POLLS {
            let status_response = transport
                .send(&HttpRequestTemplate {
                    method: "GET",
                    url: run_status_url.clone(),
                    headers: headers.clone(),
                    body: Value::Null,
                })
                .await?;
            ensure_provider_http_success(status_response.status)?;
            let found = match &status_response.body {
                Value::Object(object) => {
                    let list = object
                        .get("workflow_runs")
                        .or_else(|| object.get("items").filter(|value| value.is_array()))
                        .or_else(|| object.get("runs").filter(|value| value.is_array()))
                        .and_then(Value::as_array);
                    let listed = if let Some(list) = list {
                        let mut selected = None;
                        for run in list {
                            if response_run_id(run)?.as_deref() == Some(run_id.as_str()) {
                                selected = Some(run.clone());
                                break;
                            }
                        }
                        selected
                    } else {
                        None
                    };
                    if listed.is_some() {
                        listed
                    } else if response_run_id(&status_response.body)?.as_deref()
                        == Some(run_id.as_str())
                    {
                        Some(status_response.body.clone())
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let Some(found) = found else {
                if attempt + 1 == GITEA_COMPOSE_MAX_POLLS {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
                continue;
            };
            let raw_status = found
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_ascii_lowercase();
            if matches!(
                raw_status.as_str(),
                "queued" | "waiting" | "pending" | "running" | "in_progress"
            ) {
                if attempt + 1 == GITEA_COMPOSE_MAX_POLLS {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
                continue;
            }
            if let Some(report) = parse_candidate_composition_body(&found, request)? {
                return Ok(report);
            }
            let concluded = found
                .get("conclusion")
                .and_then(Value::as_str)
                .map(str::to_ascii_lowercase);
            if matches!(
                raw_status.as_str(),
                "failure"
                    | "failed"
                    | "timed_out"
                    | "error"
                    | "cancelled"
                    | "canceled"
                    | "startup_failure"
                    | "skipped"
                    | "neutral"
                    | "action_required"
                    | "stale"
            ) || matches!(
                concluded.as_deref(),
                Some(
                    "failure"
                        | "failed"
                        | "timed_out"
                        | "error"
                        | "cancelled"
                        | "canceled"
                        | "startup_failure"
                        | "skipped"
                        | "neutral"
                        | "action_required"
                        | "stale"
                )
            ) || (matches!(raw_status.as_str(), "completed" | "complete")
                && !matches!(concluded.as_deref(), Some("success")))
            {
                return Ok(CandidateCompositionReport {
                    status: CandidateCompositionStatus::Failed,
                    composed_commit_sha: None,
                    tree_sha: None,
                    artifact_digest: None,
                    source_commits: Vec::new(),
                    base_commit: None,
                    verified_ancestors: Vec::new(),
                    test_summary: None,
                    conflicts: Vec::new(),
                    error: Some("candidate_composition_workflow_failed".to_owned()),
                });
            }
            if attempt + 1 == GITEA_COMPOSE_MAX_POLLS {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        Ok(CandidateCompositionReport {
            status: CandidateCompositionStatus::Failed,
            composed_commit_sha: None,
            tree_sha: None,
            artifact_digest: None,
            source_commits: Vec::new(),
            base_commit: None,
            verified_ancestors: Vec::new(),
            test_summary: None,
            conflicts: Vec::new(),
            error: Some("candidate_composition_timeout".to_owned()),
        })
    }
}

impl DeploymentProvider for GiteaActionsProvider {
    fn name(&self) -> &'static str {
        "gitea_actions"
    }

    fn trigger<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
    ) -> ProviderFuture<'a, ProviderDispatch> {
        Box::pin(self.trigger_async(request))
    }

    fn poll<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
        handle: &'a Value,
    ) -> ProviderFuture<'a, ProviderStatusReport> {
        Box::pin(async move {
            validate_provider_request(request)?;
            validate_dispatch_handle(request, handle, "gitea_actions")?;
            let transport = self
                .transport
                .as_ref()
                .ok_or(ProviderError::InvalidConfig("transport"))?;
            let status_url = Self::status_url(request, handle)?;
            let headers = self.auth_headers(request)?;
            let response = transport
                .send(&HttpRequestTemplate {
                    method: "GET",
                    url: status_url,
                    headers,
                    body: Value::Null,
                })
                .await?;
            ensure_provider_http_success(response.status)?;
            let Some(selected) = select_run_from_status(&response.body, request, handle)? else {
                return Ok(ProviderStatusReport::pending());
            };
            Self::parse_status(request, &selected)
        })
    }

    fn cancel<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
        handle: &'a Value,
    ) -> ProviderFuture<'a, ProviderStatusReport> {
        Box::pin(async move {
            validate_provider_request(request)?;
            validate_dispatch_handle(request, handle, "gitea_actions")?;
            // Bind cancel to the exact dispatched destination before resolving/sending the token.
            let (base, repository, _workflow) = validate_gitea_handle_destination(request, handle)?;
            let transport = self
                .transport
                .as_ref()
                .ok_or(ProviderError::InvalidConfig("transport"))?;
            let run_id = handle
                .get("run_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| {
                    !value.is_empty()
                        && value
                            .chars()
                            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
                })
                .map(str::to_owned)
                .ok_or(ProviderError::InvalidConfig("run_id"))?;
            let headers = self.auth_headers(request)?;
            let response = transport
                .send(&HttpRequestTemplate {
                    method: "POST",
                    url: format!("{base}/api/v1/repos/{repository}/actions/runs/{run_id}/cancel"),
                    headers,
                    body: json!({}),
                })
                .await?;
            ensure_provider_http_success(response.status)?;
            validate_cancel_response_identity(request, handle, "gitea_actions", &response.body)?;
            let confirmation = parse_cancel_confirmation(response.status, &response.body)?;
            let image_tag = handle
                .get("image_tag")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let external_run_url = response_run_url(&response.body, response.location.as_deref())
                .or_else(|| {
                    handle
                        .get("external_run_url")
                        .and_then(Value::as_str)
                        .and_then(sanitize_provider_url)
                });
            match confirmation {
                CancelConfirmation::Confirmed => Ok(ProviderStatusReport {
                    status: ProviderReportedStatus::Cancelled,
                    commit_sha: Some(request.commit_sha.clone()),
                    version_tag: request.version_tag.clone(),
                    image_tag,
                    artifact_digest: None,
                    external_run_url,
                    run_id: Some(run_id.clone()),
                    error: Some("cancelled".to_owned()),
                }),
                CancelConfirmation::Pending => Ok(ProviderStatusReport {
                    status: ProviderReportedStatus::Pending,
                    commit_sha: Some(request.commit_sha.clone()),
                    version_tag: request.version_tag.clone(),
                    image_tag,
                    artifact_digest: None,
                    external_run_url,
                    run_id: Some(run_id),
                    error: Some("cancellation_pending".to_owned()),
                }),
                CancelConfirmation::Rejected => Err(ProviderError::Rejected(
                    "provider_cancel_rejected".to_owned(),
                )),
            }
        })
    }

    fn rollback<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
        _handle: &'a Value,
    ) -> ProviderFuture<'a, ProviderDispatch> {
        Box::pin(self.trigger_async(request))
    }

    fn compose_candidate<'a>(
        &'a self,
        request: &'a ProviderCandidateCompositionRequest,
    ) -> ProviderFuture<'a, CandidateCompositionReport> {
        Box::pin(self.compose_candidate_async(request))
    }
}

impl GenericWebhookProvider {
    async fn compose_candidate_async(
        &self,
        request: &ProviderCandidateCompositionRequest,
    ) -> Result<CandidateCompositionReport, ProviderError> {
        let transport = self
            .transport
            .as_ref()
            .ok_or(ProviderError::InvalidConfig("transport"))?;
        let http = build_webhook_candidate_compose_request(request, self.secrets.as_deref())?;
        let response = transport.send(&http).await?;
        ensure_provider_http_success(response.status)?;
        if let Some(report) = parse_candidate_composition_body(&response.body, request)? {
            return Ok(report);
        }
        Ok(CandidateCompositionReport {
            status: CandidateCompositionStatus::Failed,
            composed_commit_sha: None,
            tree_sha: None,
            artifact_digest: None,
            source_commits: Vec::new(),
            base_commit: None,
            verified_ancestors: Vec::new(),
            test_summary: None,
            conflicts: Vec::new(),
            error: Some("candidate_composition_report_missing".to_owned()),
        })
    }
}

fn webhook_body(request: &ProviderDeploymentRequest, event: &str, extra: Value) -> Value {
    let source_commits = request
        .candidate_facts
        .as_ref()
        .map_or_else(Vec::new, |facts| facts.source_commits.clone());
    let mut body = json!({
        "event": event,
        "deployment_id": request.deployment_id,
        "environment_id": request.environment_id,
        "project_id": request.project_id,
        "project_slug": request.project_slug,
        "environment_slug": request.environment_slug,
        "environment_kind": request.environment_kind.as_str(),
        "source_type": request.source_type.as_str(),
        "source_ref": request.source_ref,
        "commit_sha": request.commit_sha,
        "version_tag": request.version_tag,
        "image_tag": request.image_tag(),
        "artifact_digest": request.approved_artifact_digest(),
        "tree_sha": request.approved_tree_sha(),
        "source_commits": source_commits,
    });
    if let (Value::Object(target), Value::Object(extra)) = (&mut body, extra) {
        for (key, value) in extra {
            target.insert(key, value);
        }
    }
    body
}

/// Builds a signed generic webhook request for deployment events.
///
/// # Errors
///
/// Returns [`ProviderError::InvalidConfig`] when the webhook/cancel URL or secret is invalid or
/// the secret is unavailable.
pub fn build_webhook_request(
    request: &ProviderDeploymentRequest,
    event: &str,
    secret_resolver: Option<&dyn ProviderSecretResolver>,
    cancel: bool,
) -> Result<HttpRequestTemplate, ProviderError> {
    validate_provider_request(request)?;
    let key = if cancel { "cancel_url" } else { "webhook_url" };
    let url = if cancel {
        config_url_alias_field(&request.provider_config, &["cancel_url"], "cancel_url")?
            .or(config_url_alias_field(
                &request.provider_config,
                &["webhook_url", "url"],
                "webhook_url",
            )?)
            .ok_or(ProviderError::InvalidConfig(key))?
    } else {
        config_url_alias_field(
            &request.provider_config,
            &["webhook_url", "url"],
            "webhook_url",
        )?
        .ok_or(ProviderError::InvalidConfig(key))?
    };
    let secret = resolve_required_secret(request, secret_resolver)?;
    let body = webhook_body(
        request,
        event,
        if cancel {
            json!({"cancelled": true})
        } else {
            json!({})
        },
    );
    let body_bytes = serde_json::to_vec(&body).map_err(|_| ProviderError::Unavailable)?;
    let signature = hmac_sha256_hex(secret.as_bytes(), &body_bytes);
    let mut headers = BTreeMap::new();
    headers.insert("Content-Type".to_owned(), "application/json".to_owned());
    headers.insert("Accept".to_owned(), "application/json".to_owned());
    headers.insert(
        "X-Atrium-Signature".to_owned(),
        format!("sha256={signature}"),
    );
    headers.insert("X-Atrium-Event".to_owned(), event.to_owned());
    headers.insert(
        "X-Atrium-Delivery".to_owned(),
        request.deployment_id.to_string(),
    );
    Ok(HttpRequestTemplate {
        method: "POST",
        url,
        headers,
        body,
    })
}

/// Generic webhook provider adapter using HMAC-signed JSON dispatches and an optional CI status
/// URL for exact commit/tag confirmation.
#[derive(Clone, Default)]
pub struct GenericWebhookProvider {
    transport: Option<Arc<dyn ProviderHttpTransport>>,
    secrets: Option<Arc<dyn ProviderSecretResolver>>,
}

impl std::fmt::Debug for GenericWebhookProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GenericWebhookProvider")
            .field("has_transport", &self.transport.is_some())
            .field("has_secrets", &self.secrets.is_some())
            .finish()
    }
}

impl GenericWebhookProvider {
    /// Creates a generic webhook adapter with a transport and secret resolver.
    #[must_use]
    pub fn new(
        transport: Option<Arc<dyn ProviderHttpTransport>>,
        secrets: Option<Arc<dyn ProviderSecretResolver>>,
    ) -> Self {
        Self { transport, secrets }
    }

    /// Builds the signed trigger request without sending it.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError`] when configuration/secret is unavailable.
    pub fn build_dispatch(
        &self,
        request: &ProviderDeploymentRequest,
    ) -> Result<HttpRequestTemplate, ProviderError> {
        build_webhook_request(
            request,
            "deployment.requested",
            self.secrets.as_deref(),
            false,
        )
    }

    async fn trigger_async(
        &self,
        request: &ProviderDeploymentRequest,
    ) -> Result<ProviderDispatch, ProviderError> {
        validate_provider_request(request)?;
        let transport = self
            .transport
            .as_ref()
            .ok_or(ProviderError::InvalidConfig("transport"))?;
        // No operational webhook dispatch may leave Atrium without a confirmation path: reject
        // missing/invalid status_url before resolving the secret or sending the signed request.
        let status_url =
            config_url_alias_field(&request.provider_config, &["status_url"], "status_url")?
                .ok_or(ProviderError::InvalidConfig("status_url"))?;
        let http = self.build_dispatch(request)?;
        let webhook_url = http.url.clone();
        let cancel_url =
            config_url_alias_field(&request.provider_config, &["cancel_url"], "cancel_url")?;
        let response = transport.send(&http).await?;
        ensure_provider_http_success(response.status)?;
        let run_id = response_run_id(&response.body)?
            .ok_or_else(|| ProviderError::Rejected("missing_run_correlation".to_owned()))?;
        let external_run_url = response_run_url(&response.body, response.location.as_deref())
            .or_else(|| sanitize_provider_url(&status_url))
            .or_else(|| sanitize_provider_url(&webhook_url));
        let handle = json!({
            "provider": "generic_webhook",
            "deployment_id": request.deployment_id.to_string(),
            "environment_id": request.environment_id.to_string(),
            "webhook_url": webhook_url,
            "status_url": status_url,
            "cancel_url": cancel_url,
            "commit_sha": request.commit_sha,
            "version_tag": request.version_tag,
            "image_tag": request.image_tag(),
            "artifact_digest": request.approved_artifact_digest(),
            "environment_slug": request.environment_slug,
            "dispatched": true,
            "run_id": run_id,
        });
        Ok(ProviderDispatch {
            external_run_url,
            handle,
            provider_status: "building".to_owned(),
        })
    }
}

impl DeploymentProvider for GenericWebhookProvider {
    fn name(&self) -> &'static str {
        "generic_webhook"
    }

    fn trigger<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
    ) -> ProviderFuture<'a, ProviderDispatch> {
        Box::pin(self.trigger_async(request))
    }

    fn poll<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
        handle: &'a Value,
    ) -> ProviderFuture<'a, ProviderStatusReport> {
        Box::pin(async move {
            validate_provider_request(request)?;
            validate_dispatch_handle(request, handle, "generic_webhook")?;
            let (status_url, _cancel_url) = validate_webhook_handle_destination(request, handle)?;
            let transport = self
                .transport
                .as_ref()
                .ok_or(ProviderError::InvalidConfig("transport"))?;
            let mut headers = BTreeMap::new();
            headers.insert("Accept".to_owned(), "application/json".to_owned());
            let response = transport
                .send(&HttpRequestTemplate {
                    method: "GET",
                    url: status_url,
                    headers,
                    body: Value::Null,
                })
                .await?;
            ensure_provider_http_success(response.status)?;
            let Some(selected) = select_run_from_status(&response.body, request, handle)? else {
                return Ok(ProviderStatusReport::pending());
            };
            parse_status_report(request, &selected)
        })
    }

    fn cancel<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
        handle: &'a Value,
    ) -> ProviderFuture<'a, ProviderStatusReport> {
        Box::pin(async move {
            validate_provider_request(request)?;
            validate_dispatch_handle(request, handle, "generic_webhook")?;
            // Never sign/send a cancel request to a destination other than the dispatched one.
            validate_webhook_handle_destination(request, handle)?;
            let transport = self
                .transport
                .as_ref()
                .ok_or(ProviderError::InvalidConfig("transport"))?;
            let http = build_webhook_request(
                request,
                "deployment.cancelled",
                self.secrets.as_deref(),
                true,
            )?;
            let response = transport.send(&http).await?;
            ensure_provider_http_success(response.status)?;
            validate_cancel_response_identity(request, handle, "generic_webhook", &response.body)?;
            let confirmation = parse_cancel_confirmation(response.status, &response.body)?;
            let run_id = handle
                .get("run_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            let image_tag = handle
                .get("image_tag")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let external_run_url = response_run_url(&response.body, response.location.as_deref());
            match confirmation {
                CancelConfirmation::Confirmed => Ok(ProviderStatusReport {
                    status: ProviderReportedStatus::Cancelled,
                    commit_sha: Some(request.commit_sha.clone()),
                    version_tag: request.version_tag.clone(),
                    image_tag,
                    artifact_digest: None,
                    external_run_url,
                    run_id,
                    error: Some("cancelled".to_owned()),
                }),
                CancelConfirmation::Pending => Ok(ProviderStatusReport {
                    status: ProviderReportedStatus::Pending,
                    commit_sha: Some(request.commit_sha.clone()),
                    version_tag: request.version_tag.clone(),
                    image_tag,
                    artifact_digest: None,
                    external_run_url,
                    run_id,
                    error: Some("cancellation_pending".to_owned()),
                }),
                CancelConfirmation::Rejected => Err(ProviderError::Rejected(
                    "provider_cancel_rejected".to_owned(),
                )),
            }
        })
    }

    fn rollback<'a>(
        &'a self,
        request: &'a ProviderDeploymentRequest,
        _handle: &'a Value,
    ) -> ProviderFuture<'a, ProviderDispatch> {
        Box::pin(self.trigger_async(request))
    }

    fn compose_candidate<'a>(
        &'a self,
        request: &'a ProviderCandidateCompositionRequest,
    ) -> ProviderFuture<'a, CandidateCompositionReport> {
        Box::pin(self.compose_candidate_async(request))
    }
}

/// ORCHID-like reference fixture: Gitea Actions builds an image tag and a Watchtower-style agent
/// rolls out the new image only when the running image tag matches the exact commit-derived tag.
#[derive(Debug, Default)]
pub struct WatchtowerAlphaFixture {
    running_image_tag: Mutex<Option<String>>,
    running_commit_sha: Mutex<Option<String>>,
}

impl WatchtowerAlphaFixture {
    /// Deterministic image tag for a repository and exact commit.
    #[must_use]
    pub fn image_tag(repository: &str, commit_sha: &str) -> String {
        format!(
            "{repository}:{}",
            &commit_sha.to_ascii_lowercase()[..commit_sha.len().min(12)]
        )
    }

    /// Applies a provider build/rollout event only when the image tag matches the exact expected
    /// commit tag; returns true when the running commit changed.
    pub fn rollout(&self, repository: &str, expected_commit: &str, image_tag: &str) -> bool {
        let expected_tag = Self::image_tag(repository, expected_commit);
        if image_tag != expected_tag {
            return false;
        }
        *self.running_image_tag.lock().expect("lock") = Some(image_tag.to_owned());
        *self.running_commit_sha.lock().expect("lock") = Some(expected_commit.to_ascii_lowercase());
        true
    }

    /// Returns the currently running commit sha after a verified rollout.
    #[must_use]
    pub fn running_commit(&self) -> Option<String> {
        self.running_commit_sha.lock().expect("lock").clone()
    }

    /// Returns the currently running image tag.
    #[must_use]
    pub fn running_image_tag(&self) -> Option<String> {
        self.running_image_tag.lock().expect("lock").clone()
    }
}

/// Validates provider-specific configuration shape and non-secret fields.
///
/// Core secret validation already rejects secret-like keys/values; this additionally rejects
/// unknown keys (so raw credentials cannot hide under arbitrary names), malformed/credentialed
/// provider URLs and unsafe workflow/ref/repository values before configuration is persisted or
/// returned by the API.
///
/// # Errors
///
/// Returns [`ProviderError::InvalidConfig`] with the offending non-secret field name.
pub fn validate_provider_config_shape(config: &Value) -> Result<(), ProviderError> {
    if push::enabled(config) {
        return push::Config::parse(config).map(|_| ());
    }
    let object = config
        .as_object()
        .ok_or(ProviderError::InvalidConfig("provider_config"))?;
    let provider = object
        .get("provider")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(ProviderError::InvalidConfig("provider"))?
        .to_ascii_lowercase();
    let allowed: &[&str] = match provider.as_str() {
        "gitea_actions" | "gitea" => &[
            "provider",
            "secret_ref",
            "image_repository",
            "base_url",
            "gitea_url",
            "repository",
            "workflow",
            "ref",
            "candidate_workflow",
        ],
        "generic_webhook" | "webhook" => &[
            "provider",
            "secret_ref",
            "image_repository",
            "webhook_url",
            "url",
            "status_url",
            "cancel_url",
        ],
        "fake" => &[
            "provider",
            "secret_ref",
            "image_repository",
            "fake_outcome",
            "fake_candidate_outcome",
        ],
        _ => return Err(ProviderError::InvalidConfig("provider")),
    };
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(ProviderError::InvalidConfig("unknown_key"));
        }
    }
    if let Some(reference) = object.get("secret_ref") {
        let Some(reference) = reference.as_str() else {
            return Err(ProviderError::InvalidConfig("secret_ref"));
        };
        if !is_allowed_secret_reference(reference) || looks_like_raw_secret(reference) {
            return Err(ProviderError::InvalidConfig("secret_ref"));
        }
    }
    if let Some(image) = object.get("image_repository").and_then(Value::as_str) {
        let image = image.trim();
        if image.is_empty()
            || image.len() > 512
            || image
                .chars()
                .any(|ch| ch.is_control() || ch.is_whitespace() || matches!(ch, '@' | '?' | '#'))
        {
            return Err(ProviderError::InvalidConfig("image_repository"));
        }
    }
    match provider.as_str() {
        "gitea_actions" | "gitea" => {
            config_url_alias_field(config, &["base_url", "gitea_url"], "base_url")?;
            if let Some(value) = object.get("repository") {
                let Some(value) = value.as_str() else {
                    return Err(ProviderError::InvalidConfig("repository"));
                };
                let trimmed = value.trim();
                if trimmed.contains("..")
                    || trimmed.starts_with('/')
                    || trimmed.ends_with('/')
                    || !trimmed.contains('/')
                    || trimmed
                        .chars()
                        .any(|ch| ch.is_control() || ch.is_whitespace())
                {
                    return Err(ProviderError::InvalidConfig("repository"));
                }
            }
            if let Some(value) = object.get("workflow") {
                let Some(value) = value.as_str() else {
                    return Err(ProviderError::InvalidConfig("workflow"));
                };
                let trimmed = value.trim();
                if trimmed.is_empty() || trimmed.contains("..") || trimmed.starts_with('/') {
                    return Err(ProviderError::InvalidConfig("workflow"));
                }
            }
            if let Some(value) = object.get("candidate_workflow") {
                let Some(value) = value.as_str() else {
                    return Err(ProviderError::InvalidConfig("candidate_workflow"));
                };
                let trimmed = value.trim();
                if trimmed.is_empty() || trimmed.contains("..") || trimmed.starts_with('/') {
                    return Err(ProviderError::InvalidConfig("candidate_workflow"));
                }
            }
            if let Some(value) = object.get("ref") {
                let Some(value) = value.as_str() else {
                    return Err(ProviderError::InvalidConfig("ref"));
                };
                if looks_like_raw_secret(value)
                    || validate_ref_value(value).is_err()
                    || is_protected_branch(value)
                {
                    return Err(ProviderError::InvalidConfig("ref"));
                }
            }
        }
        "generic_webhook" | "webhook" => {
            config_url_alias_field(config, &["webhook_url", "url"], "webhook_url")?;
            config_url_alias_field(config, &["status_url"], "status_url")?
                .ok_or(ProviderError::InvalidConfig("status_url"))?;
            config_url_alias_field(config, &["cancel_url"], "cancel_url")?;
        }
        "fake" => {
            if let Some(outcome) = object.get("fake_outcome").and_then(Value::as_str) {
                if !matches!(
                    outcome.to_ascii_lowercase().as_str(),
                    "succeed"
                        | "fail"
                        | "pending"
                        | "mismatch"
                        | "deploying"
                        | "cancel"
                        | "missing_digest"
                        | "mismatch_digest"
                ) {
                    return Err(ProviderError::InvalidConfig("fake_outcome"));
                }
            }
            if let Some(outcome) = object.get("fake_candidate_outcome").and_then(Value::as_str) {
                if !matches!(
                    outcome.to_ascii_lowercase().as_str(),
                    "succeed"
                        | "conflict"
                        | "tests_failed"
                        | "fail"
                        | "mismatch_sources"
                        | "missing_identity"
                        | "wrong_base"
                        | "missing_base"
                        | "unverified_ancestry"
                ) {
                    return Err(ProviderError::InvalidConfig("fake_candidate_outcome"));
                }
            }
        }
        _ => return Err(ProviderError::InvalidConfig("provider")),
    }
    Ok(())
}

fn validate_ref_value(value: &str) -> Result<(), ProviderError> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 256
        || trimmed.starts_with('-')
        || trimmed.contains("..")
        || trimmed.contains("//")
        || trimmed.contains('@')
        || trimmed.contains('\\')
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(ProviderError::InvalidConfig("ref"));
    }
    Ok(())
}

/// Registry selecting a provider adapter from non-secret `provider_config.provider`.
///
/// The default registry contains only operational adapters (`gitea_actions`, `generic_webhook`)
/// with the real HTTP transport and environment-backed secret resolver. Test registries are
/// fully isolated: they never carry a real HTTP transport, never resolve process environment
/// secrets and never enable the simulated fake provider unless explicitly constructed with
/// [`Self::with_fake`].
#[derive(Clone)]
pub struct EnvironmentProviderRegistry {
    fake: Option<Arc<FakeProvider>>,
    gitea: Arc<GiteaActionsProvider>,
    webhook: Arc<GenericWebhookProvider>,
}

impl Default for EnvironmentProviderRegistry {
    fn default() -> Self {
        let transport = ReqwestHttpTransport::optional();
        let secrets: Arc<dyn ProviderSecretResolver> = Arc::new(EnvSecretResolver);
        Self {
            fake: None,
            gitea: Arc::new(GiteaActionsProvider::new(
                transport.clone(),
                Some(secrets.clone()),
            )),
            webhook: Arc::new(GenericWebhookProvider::new(transport, Some(secrets))),
        }
    }
}

impl std::fmt::Debug for EnvironmentProviderRegistry {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EnvironmentProviderRegistry")
            .field("fake_enabled", &self.fake.is_some())
            .finish_non_exhaustive()
    }
}

impl EnvironmentProviderRegistry {
    /// Base for test/fixture registries with no HTTP transport and no environment secret resolver.
    fn isolated() -> Self {
        Self {
            fake: None,
            gitea: Arc::new(GiteaActionsProvider::new(None, None)),
            webhook: Arc::new(GenericWebhookProvider::new(None, None)),
        }
    }

    /// Creates an isolated test registry with an explicit Gitea fixture adapter.
    #[must_use]
    pub fn with_gitea(gitea: GiteaActionsProvider) -> Self {
        Self {
            gitea: Arc::new(gitea),
            ..Self::isolated()
        }
    }

    /// Explicit test-only registry enabling the deterministic fake provider. All other adapters
    /// remain isolated (no real transport and no environment secret resolution).
    #[must_use]
    pub fn with_fake() -> Self {
        Self {
            fake: Some(Arc::new(FakeProvider)),
            ..Self::isolated()
        }
    }

    /// Explicit test-only registry with fake provider plus a fixture Gitea adapter.
    #[must_use]
    pub fn with_fake_and_gitea(gitea: GiteaActionsProvider) -> Self {
        Self {
            fake: Some(Arc::new(FakeProvider)),
            gitea: Arc::new(gitea),
            ..Self::isolated()
        }
    }

    /// Explicit test-only registry with fake plus configured webhook adapter.
    #[must_use]
    pub fn with_fake_and_webhook(webhook: GenericWebhookProvider) -> Self {
        Self {
            fake: Some(Arc::new(FakeProvider)),
            webhook: Arc::new(webhook),
            ..Self::isolated()
        }
    }

    /// Returns true when the simulated fake provider is explicitly enabled (tests only).
    #[must_use]
    pub fn fake_enabled(&self) -> bool {
        self.fake.is_some()
    }

    /// Selects the provider adapter for non-secret provider config.
    ///
    /// # Errors
    ///
    /// Returns [`ProviderError::InvalidConfig`] for missing/unsupported provider labels,
    /// including `fake` unless the registry was explicitly constructed with [`Self::with_fake`].
    pub fn for_config(&self, config: &Value) -> Result<Arc<dyn DeploymentProvider>, ProviderError> {
        let provider = config
            .get("provider")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or(ProviderError::InvalidConfig("provider"))?
            .to_ascii_lowercase();
        match provider.as_str() {
            "fake" => self
                .fake
                .clone()
                .map(|provider| provider as Arc<dyn DeploymentProvider>)
                .ok_or(ProviderError::InvalidConfig("provider")),
            "gitea_actions" | "gitea" => Ok(self.gitea.clone()),
            "generic_webhook" | "webhook" => Ok(self.webhook.clone()),
            _ => Err(ProviderError::InvalidConfig("provider")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use uuid::Uuid;

    fn request(config: Value, version: Option<&str>) -> ProviderDeploymentRequest {
        let project_id = Uuid::now_v7();
        let mut secret_bindings = Vec::new();
        if let Ok(requirements) = provider_secret_binding_requirements(&config) {
            for requirement in requirements {
                secret_bindings.push(ProviderSecretBinding {
                    project_id,
                    provider: requirement.provider,
                    secret_ref: requirement.secret_ref,
                    destination: requirement.destination,
                    authorized_by: Uuid::now_v7(),
                });
            }
        }
        ProviderDeploymentRequest {
            deployment_id: Uuid::now_v7(),
            environment_id: Uuid::now_v7(),
            project_id,
            project_slug: "orchid".to_owned(),
            environment_slug: "alpha".to_owned(),
            environment_kind: EnvironmentKind::Alpha,
            source_type: DeploymentSourceType::Commit,
            source_ref: Some("dev".to_owned()),
            commit_sha: "abc123def4567890abc123def4567890abc123de".to_owned(),
            version_tag: version.map(str::to_owned),
            provider_config: config,
            candidate_facts: None,
            secret_bindings,
        }
    }

    struct RecordingTransport {
        responses: Mutex<Vec<Result<ProviderHttpResponse, ProviderError>>>,
        requests: Mutex<Vec<HttpRequestTemplate>>,
    }

    impl RecordingTransport {
        fn new(responses: Vec<ProviderHttpResponse>) -> Self {
            Self {
                responses: Mutex::new(responses.into_iter().map(Ok).collect()),
                requests: Mutex::new(Vec::new()),
            }
        }

        fn requests(&self) -> Vec<HttpRequestTemplate> {
            self.requests.lock().expect("lock").clone()
        }
    }

    impl ProviderHttpTransport for RecordingTransport {
        fn send<'a>(
            &'a self,
            request: &'a HttpRequestTemplate,
        ) -> ProviderFuture<'a, ProviderHttpResponse> {
            Box::pin(async move {
                self.requests.lock().expect("lock").push(request.clone());
                self.responses.lock().expect("lock").remove(0)
            })
        }
    }

    fn response(body: Value) -> ProviderHttpResponse {
        ProviderHttpResponse {
            status: 200,
            body,
            location: None,
        }
    }

    #[tokio::test]
    async fn fake_provider_never_reports_mismatched_commit_as_success() {
        let provider = FakeProvider;
        let ok_request = request(json!({"provider": "fake"}), Some("v1"));
        let dispatch = provider.trigger(&ok_request).await.expect("dispatch");
        assert_eq!(dispatch.provider_status, "building");
        let report = provider
            .poll(&ok_request, &dispatch.handle)
            .await
            .expect("poll");
        assert_eq!(report.status, ProviderReportedStatus::Succeeded);
        assert_eq!(
            report.commit_sha.as_deref(),
            Some(ok_request.commit_sha.as_str())
        );
        let mismatch = request(
            json!({"provider": "fake", "fake_outcome": "mismatch"}),
            None,
        );
        let mismatch_dispatch = provider.trigger(&mismatch).await.expect("dispatch");
        let report = provider
            .poll(&mismatch, &mismatch_dispatch.handle)
            .await
            .expect("poll");
        assert_eq!(report.status, ProviderReportedStatus::Succeeded);
        assert_ne!(
            report.commit_sha.as_deref(),
            Some(mismatch.commit_sha.as_str())
        );
        let failed = request(json!({"provider": "fake", "fake_outcome": "fail"}), None);
        let failed_dispatch = provider.trigger(&failed).await.expect("dispatch");
        assert_eq!(
            provider
                .poll(&failed, &failed_dispatch.handle)
                .await
                .expect("poll")
                .status,
            ProviderReportedStatus::Failed
        );
        let pending = request(json!({"provider": "fake", "fake_outcome": "pending"}), None);
        let pending_dispatch = provider.trigger(&pending).await.expect("dispatch");
        assert_eq!(
            provider
                .poll(&pending, &pending_dispatch.handle)
                .await
                .expect("poll")
                .status,
            ProviderReportedStatus::Pending
        );
    }

    #[tokio::test]
    async fn gitea_dispatch_is_signed_and_never_persists_secret_in_handle() {
        let resolver = MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )]);
        let transport = Arc::new(RecordingTransport::new(vec![response(json!({
            "id": 42,
            "html_url": "https://gitea.example.invalid/atrium/orchid/actions/runs/42"
        }))]));
        let provider = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
        let config = json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/orchid",
            "workflow": ".gitea/workflows/deploy.yml",
            "ref": "dev",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/gitea-token"
        });
        let req = request(config.clone(), Some("v1.2.3"));
        let dispatch = provider.trigger(&req).await.expect("trigger");
        let handle_text = dispatch.handle.to_string();
        assert!(!handle_text.contains("TEST_GITEA_SECRET_VALUE"));
        assert_eq!(
            dispatch.handle["image_tag"],
            "registry.example.invalid/atrium/orchid:abc123def456"
        );
        assert_eq!(dispatch.handle["dispatch_event"], "workflow_dispatch");
        assert_eq!(dispatch.handle["run_id"], "42");
        assert_eq!(
            dispatch.external_run_url.as_deref(),
            Some("https://gitea.example.invalid/atrium/orchid/actions/runs/42")
        );
        let sent = transport.requests();
        assert_eq!(
            sent.len(),
            1,
            "trigger must actually dispatch over the transport"
        );
        let http = &sent[0];
        assert!(http.url.ends_with(
            "/api/v1/repos/atrium/orchid/actions/workflows/.gitea/workflows/deploy.yml/dispatches"
        ));
        assert_eq!(
            http.headers["Authorization"],
            "token TEST_GITEA_SECRET_VALUE"
        );
        let body_bytes = serde_json::to_vec(&http.body).expect("body");
        let signature = &http.headers["X-Atrium-Signature"];
        assert!(verify_signature(
            b"TEST_GITEA_SECRET_VALUE",
            &body_bytes,
            signature
        ));
        assert!(!verify_signature(b"wrong", &body_bytes, signature));
        assert_eq!(http.body["inputs"]["commit_sha"], req.commit_sha);
        assert_eq!(
            http.body["inputs"]["image_tag"],
            "registry.example.invalid/atrium/orchid:abc123def456"
        );
        assert_eq!(http.body["inputs"]["version_tag"], "v1.2.3");
        let built = provider.build_dispatch(&req).expect("signed request");
        assert_eq!(
            built.headers["X-Atrium-Signature"],
            http.headers["X-Atrium-Signature"]
        );
        // Secret-like raw values in config are rejected by core validation.
        assert!(!is_allowed_secret_reference("ghp_raw"));
    }

    #[test]
    fn gitea_status_requires_exact_commit_tag_and_image_tag_for_success() {
        let config = json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/orchid",
            "workflow": "deploy.yml",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/gitea-token"
        });
        let req = request(config, Some("v1.2.3"));
        let image = req.image_tag().expect("image tag");
        let ok = json!({
            "status": "completed",
            "conclusion": "success",
            "head_sha": req.commit_sha,
            "version_tag": "v1.2.3",
            "image_tag": image,
            "html_url": "https://gitea.example.invalid/atrium/orchid/actions/runs/1"
        });
        let report = GiteaActionsProvider::parse_status(&req, &ok).expect("parse");
        assert_eq!(report.status, ProviderReportedStatus::Succeeded);
        assert_eq!(report.commit_sha.as_deref(), Some(req.commit_sha.as_str()));

        let wrong_commit = json!({
            "status": "completed",
            "conclusion": "success",
            "head_sha": "f".repeat(40),
            "version_tag": "v1.2.3",
            "image_tag": image,
        });
        let report = GiteaActionsProvider::parse_status(&req, &wrong_commit).expect("parse");
        assert_eq!(report.status, ProviderReportedStatus::Failed);
        assert_eq!(
            report.error.as_deref(),
            Some("commit_confirmation_mismatch")
        );

        let missing_commit = json!({
            "status": "success",
            "version_tag": "v1.2.3"
        });
        let report = GiteaActionsProvider::parse_status(&req, &missing_commit).expect("parse");
        assert_eq!(report.status, ProviderReportedStatus::Failed);
        assert_eq!(report.error.as_deref(), Some("missing_commit_confirmation"));

        let wrong_tag = json!({
            "status": "success",
            "head_sha": req.commit_sha,
            "version_tag": "v9.9.9",
            "image_tag": image,
        });
        let report = GiteaActionsProvider::parse_status(&req, &wrong_tag).expect("parse");
        assert_eq!(report.status, ProviderReportedStatus::Failed);
        assert_eq!(report.error.as_deref(), Some("tag_confirmation_mismatch"));

        let wrong_image = json!({
            "status": "success",
            "head_sha": req.commit_sha,
            "version_tag": "v1.2.3",
            "image_tag": "registry.example.invalid/atrium/orchid:000000000000",
        });
        let report = GiteaActionsProvider::parse_status(&req, &wrong_image).expect("parse");
        assert_eq!(report.status, ProviderReportedStatus::Failed);
        assert_eq!(report.error.as_deref(), Some("image_tag_mismatch"));

        let missing_image = json!({
            "status": "success",
            "head_sha": req.commit_sha,
            "version_tag": "v1.2.3",
        });
        let report = GiteaActionsProvider::parse_status(&req, &missing_image).expect("parse");
        assert_eq!(report.status, ProviderReportedStatus::Failed);
        assert_eq!(
            report.error.as_deref(),
            Some("missing_image_tag_confirmation")
        );

        let running = json!({"status": "running"});
        assert_eq!(
            GiteaActionsProvider::parse_status(&req, &running)
                .expect("parse")
                .status,
            ProviderReportedStatus::Building
        );
        let queued = json!({"status": "waiting"});
        assert_eq!(
            GiteaActionsProvider::parse_status(&req, &queued)
                .expect("parse")
                .status,
            ProviderReportedStatus::Pending
        );
    }

    #[test]
    fn terminal_provider_conclusions_map_to_terminal_failed_or_cancelled() {
        let config = json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/orchid",
            "workflow": "deploy.yml",
            "secret_ref": "secret://atrium/gitea-token"
        });
        let req = request(config, Some("v1.2.3"));
        let cancelled = json!({
            "status": "completed",
            "conclusion": "cancelled",
            "head_sha": req.commit_sha,
            "version_tag": "v1.2.3"
        });
        let report = GiteaActionsProvider::parse_status(&req, &cancelled).expect("parse");
        assert_eq!(report.status, ProviderReportedStatus::Cancelled);
        assert_eq!(report.error.as_deref(), Some("provider_cancelled"));

        for conclusion in [
            "failure",
            "timed_out",
            "startup_failure",
            "skipped",
            "neutral",
            "action_required",
            "stale",
        ] {
            let status = json!({
                "status": "completed",
                "conclusion": conclusion,
                "head_sha": req.commit_sha,
                "version_tag": "v1.2.3"
            });
            let report = GiteaActionsProvider::parse_status(&req, &status).expect("parse");
            assert_eq!(
                report.status,
                ProviderReportedStatus::Failed,
                "conclusion {conclusion} must be terminal failed"
            );
            assert_eq!(report.error.as_deref(), Some("provider_failed"));
        }

        // A completed run without a success conclusion must also fail closed, never stay
        // indefinitely building.
        let completed_without_conclusion = json!({
            "status": "completed",
            "head_sha": req.commit_sha,
            "version_tag": "v1.2.3"
        });
        let report =
            GiteaActionsProvider::parse_status(&req, &completed_without_conclusion).expect("parse");
        assert_eq!(report.status, ProviderReportedStatus::Failed);
        assert_eq!(
            report.error.as_deref(),
            Some("provider_conclusion_not_success")
        );

        // Candidate composition conclusions follow the same terminal mapping.
        let request = ProviderCandidateCompositionRequest {
            project_id: req.project_id,
            project_slug: req.project_slug.clone(),
            environment_id: req.environment_id,
            environment_slug: req.environment_slug.clone(),
            composition: CandidateCompositionRequest {
                project_id: req.project_id.to_string(),
                environment_id: req.environment_id.to_string(),
                name: "candidate".to_owned(),
                base_commit: "0".repeat(40),
                tasks: Vec::new(),
            },
            request_digest: "digest".to_owned(),
            provider_config: req.provider_config.clone(),
            secret_bindings: req.secret_bindings.clone(),
        };
        let body = json!({
            "status": "completed",
            "conclusion": "cancelled",
            "composed_commit_sha": "a".repeat(40),
            "tree_sha": "b".repeat(40),
            "artifact_digest": format!("sha256:{}", "c".repeat(64)),
            "source_commits": []
        });
        let report = parse_candidate_composition_body(&body, &request)
            .expect("parse")
            .expect("report");
        assert_eq!(report.status, CandidateCompositionStatus::Failed);
    }

    #[test]
    fn contradictory_provider_status_evidence_fails_closed_before_success() {
        let config = json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/orchid",
            "workflow": "deploy.yml",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/gitea-token"
        });
        let req = request(config, Some("v1.2.3"));
        let image = req.image_tag().expect("image tag");
        let base_success = json!({
            "status": "success",
            "head_sha": req.commit_sha,
            "version_tag": "v1.2.3",
            "image_tag": image,
        });
        for contradictory in [
            json!({
                "status": "success",
                "conclusion": "failure",
                "head_sha": req.commit_sha,
                "version_tag": "v1.2.3",
                "image_tag": image,
            }),
            json!({
                "status": "completed",
                "conclusion": "success",
                "failed": true,
                "head_sha": req.commit_sha,
                "version_tag": "v1.2.3",
                "image_tag": image,
            }),
            json!({
                "status": "success",
                "cancelled": true,
                "head_sha": req.commit_sha,
                "version_tag": "v1.2.3",
                "image_tag": image,
            }),
            json!({
                "status": "running",
                "conclusion": "failure",
                "head_sha": req.commit_sha,
            }),
            json!({
                "status": "queued",
                "conclusion": "success",
                "head_sha": req.commit_sha,
            }),
            json!({
                "status": "success",
                "success": false,
                "head_sha": req.commit_sha,
                "version_tag": "v1.2.3",
                "image_tag": image,
            }),
            json!({
                "status": "completed",
                "conclusion": "success",
                "error": "deploy failed after migration",
                "head_sha": req.commit_sha,
                "version_tag": "v1.2.3",
                "image_tag": image,
            }),
            json!({
                "status": "cancelled",
                "cancelled": false,
                "head_sha": req.commit_sha,
                "version_tag": "v1.2.3",
                "image_tag": image,
            }),
            json!({
                "status": "running",
                "success": true,
                "head_sha": req.commit_sha,
            }),
        ] {
            let report = GiteaActionsProvider::parse_status(&req, &contradictory)
                .expect("contradictory status must parse as a failed report");
            assert_eq!(
                report.status,
                ProviderReportedStatus::Failed,
                "contradictory payload must fail closed: {contradictory}"
            );
            assert_eq!(
                report.error.as_deref(),
                Some("contradictory_provider_evidence"),
                "{contradictory}"
            );
        }
        let consistent_running = json!({
            "status": "running",
            "cancelled": false,
            "head_sha": req.commit_sha,
        });
        assert_eq!(
            GiteaActionsProvider::parse_status(&req, &consistent_running)
                .expect("parse")
                .status,
            ProviderReportedStatus::Building
        );
        let mut consistent_success = base_success.clone();
        consistent_success["failed"] = Value::Bool(false);
        consistent_success["cancelled"] = Value::Bool(false);
        assert_eq!(
            GiteaActionsProvider::parse_status(&req, &consistent_success)
                .expect("parse")
                .status,
            ProviderReportedStatus::Succeeded
        );
        // A generic-webhook completion carrying the boolean success flag without a Gitea
        // `conclusion` field must still be treated as an unambiguous success.
        let completed_boolean_success = json!({
            "status": "completed",
            "success": true,
            "head_sha": req.commit_sha,
            "version_tag": "v1.2.3",
            "image_tag": image,
        });
        assert_eq!(
            GiteaActionsProvider::parse_status(&req, &completed_boolean_success)
                .expect("parse")
                .status,
            ProviderReportedStatus::Succeeded
        );
    }

    #[tokio::test]
    async fn gitea_poll_selects_matching_run_and_cancel_sends_authenticated_request() {
        let resolver = MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )]);
        let req = request(
            json!({
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "workflow": "deploy.yml",
                "image_repository": "registry.example.invalid/atrium/orchid",
                "secret_ref": "secret://atrium/gitea-token"
            }),
            Some("v1.2.3"),
        );
        let image = req.image_tag().expect("image");
        let transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"id": 42})),
            response(json!({
                "workflow_runs": [
                    {"id": 7, "status": "success", "head_sha": "f".repeat(40), "version_tag": "v1.2.3", "image_tag": image},
                    {"id": 42, "status": "completed", "conclusion": "success", "head_sha": req.commit_sha, "version_tag": "v1.2.3", "image_tag": image, "html_url": "https://gitea.example.invalid/runs/42"}
                ]
            })),
            response(json!({"status": "cancelled"})),
        ]));
        let provider = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
        let dispatch = provider.trigger(&req).await.expect("trigger");
        assert_eq!(dispatch.handle["run_id"], "42");
        let report = provider.poll(&req, &dispatch.handle).await.expect("poll");
        assert_eq!(report.status, ProviderReportedStatus::Succeeded);
        assert_eq!(report.commit_sha.as_deref(), Some(req.commit_sha.as_str()));
        let cancelled = provider
            .cancel(&req, &dispatch.handle)
            .await
            .expect("cancel");
        assert_eq!(cancelled.status, ProviderReportedStatus::Cancelled);
        let requests = transport.requests();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[1].method, "GET");
        assert!(requests[1].headers["Authorization"].starts_with("token "));
        assert_eq!(requests[2].method, "POST");
        assert!(requests[2].url.ends_with("/actions/runs/42/cancel"));
        assert_eq!(
            requests[2].headers["Authorization"],
            "token TEST_GITEA_SECRET_VALUE"
        );
    }

    #[tokio::test]
    async fn gitea_cancel_requires_confirmation_and_never_terminates_on_pending_or_negative() {
        let resolver = MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )]);
        let req = request(
            json!({
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "workflow": "deploy.yml",
                "image_repository": "registry.example.invalid/atrium/orchid",
                "secret_ref": "secret://atrium/gitea-token"
            }),
            Some("v1.2.3"),
        );
        let image = req.image_tag().expect("image");
        let other_commit = "c".repeat(40);
        let transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"id": 42})),
            response(json!({"status": "pending"})),
            response(json!({"status": "failed"})),
            response(json!({"cancelled": false, "error": "run cannot be cancelled"})),
            // Contradictory status fields: explicit confirmation alongside a running state.
            response(json!({"cancelled": true, "status": "running"})),
            // Contradictory explicit false alongside a cancelled status.
            response(json!({"cancelled": false, "status": "cancelled"})),
            // Mismatched run identity echoed by the provider.
            response(json!({"id": 99, "status": "cancelled"})),
            // Mismatched commit identity echoed by the provider.
            response(json!({"status": "cancelled", "head_sha": other_commit})),
            // Mismatched image/tag identity echoed by the provider.
            response(json!({"status": "cancelled", "tag": "v9.9.9", "image_tag": "other:tag"})),
            ProviderHttpResponse {
                status: 204,
                body: Value::Null,
                location: None,
            },
        ]));
        let provider = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
        let dispatch = provider.trigger(&req).await.expect("trigger");
        let pending = provider
            .cancel(&req, &dispatch.handle)
            .await
            .expect("pending cancel report");
        assert_eq!(pending.status, ProviderReportedStatus::Pending);
        assert_eq!(pending.error.as_deref(), Some("cancellation_pending"));
        let failed_status = provider.cancel(&req, &dispatch.handle).await;
        assert!(
            matches!(failed_status, Err(ProviderError::Rejected(code)) if code == "provider_cancel_rejected")
        );
        let negative = provider.cancel(&req, &dispatch.handle).await;
        assert!(
            matches!(negative, Err(ProviderError::Rejected(code)) if code == "provider_cancel_rejected")
        );
        for _ in 0..2 {
            let contradictory = provider.cancel(&req, &dispatch.handle).await;
            assert!(
                matches!(contradictory, Err(ProviderError::Rejected(code)) if code == "provider_cancel_rejected")
            );
        }
        for _ in 0..3 {
            let mismatched = provider.cancel(&req, &dispatch.handle).await;
            assert!(
                matches!(mismatched, Err(ProviderError::Rejected(code)) if code == "provider_cancel_identity_mismatch")
            );
        }
        let confirmed = provider
            .cancel(&req, &dispatch.handle)
            .await
            .expect("confirmed cancel");
        assert_eq!(confirmed.status, ProviderReportedStatus::Cancelled);
        assert_eq!(
            confirmed.commit_sha.as_deref(),
            Some(req.commit_sha.as_str())
        );
        assert_eq!(confirmed.version_tag.as_deref(), Some("v1.2.3"));
        assert_eq!(confirmed.image_tag.as_deref(), Some(image.as_str()));
        assert_eq!(confirmed.run_id.as_deref(), Some("42"));
        let requests = transport.requests();
        assert_eq!(requests.len(), 10);
        for cancel_request in &requests[1..] {
            assert_eq!(cancel_request.method, "POST");
            assert!(cancel_request.url.ends_with("/actions/runs/42/cancel"));
            assert_eq!(
                cancel_request.headers["Authorization"],
                "token TEST_GITEA_SECRET_VALUE"
            );
        }
    }

    #[tokio::test]
    async fn gitea_poll_binds_opened_run_and_sanitizes_provider_urls() {
        let resolver = MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )]);
        let req = request(
            json!({
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "workflow": "deploy.yml",
                "image_repository": "registry.example.invalid/atrium/orchid",
                "secret_ref": "secret://atrium/gitea-token"
            }),
            Some("v1.2.3"),
        );
        let image = req.image_tag().expect("image");
        let transport = Arc::new(RecordingTransport::new(vec![
            response(json!({
                "id": 42,
                "html_url": "https://user:TEST_GITEA_SECRET_VALUE@gitea.example.invalid/atrium/orchid/actions/runs/42"
            })),
            response(json!({
                "workflow_runs": [
                    {
                        "id": 7,
                        "status": "completed",
                        "conclusion": "success",
                        "head_sha": req.commit_sha,
                        "version_tag": "v1.2.3",
                        "image_tag": image,
                        "html_url": "https://gitea.example.invalid/runs/7"
                    },
                    {
                        "id": 42,
                        "status": "running",
                        "head_sha": req.commit_sha,
                        "version_tag": "v1.2.3",
                        "image_tag": image,
                        "html_url": "https://user:TEST_GITEA_SECRET_VALUE@gitea.example.invalid/runs/42"
                    }
                ]
            })),
            response(json!({
                "workflow_runs": [
                    {
                        "id": 42,
                        "status": "completed",
                        "conclusion": "success",
                        "head_sha": req.commit_sha,
                        "version_tag": "v1.2.3",
                        "image_tag": image,
                        "html_url": "https://gitea.example.invalid/runs/42?token=TEST_GITEA_SECRET_VALUE"
                    }
                ]
            })),
        ]));
        let provider = GiteaActionsProvider::new(Some(transport), Some(Arc::new(resolver)));
        let dispatch = provider.trigger(&req).await.expect("trigger");
        assert_eq!(dispatch.handle["run_id"], "42");
        assert_eq!(
            dispatch.handle["deployment_id"],
            req.deployment_id.to_string()
        );
        assert_eq!(dispatch.handle["dispatched"], true);
        let dispatch_url = dispatch.external_run_url.expect("safe fallback url");
        assert!(!dispatch_url.contains("TEST_GITEA_SECRET_VALUE"));

        let first_poll = provider.poll(&req, &dispatch.handle).await.expect("poll");
        assert_eq!(first_poll.status, ProviderReportedStatus::Building);
        assert_eq!(first_poll.external_run_url, None);

        let second_poll = provider.poll(&req, &dispatch.handle).await.expect("poll");
        assert_eq!(second_poll.status, ProviderReportedStatus::Succeeded);
        assert_eq!(second_poll.external_run_url, None);
        assert!(
            !second_poll
                .external_run_url
                .unwrap_or_default()
                .contains("token")
        );

        let mut tampered = dispatch.handle.clone();
        tampered["deployment_id"] = json!(Uuid::now_v7().to_string());
        assert_eq!(
            provider.poll(&req, &tampered).await.err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );
    }

    #[tokio::test]
    async fn provider_returned_urls_are_sanitized_and_handles_must_match_dispatch() {
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1"),
            Some("https://ci.example.invalid/runs/1".to_owned())
        );
        assert_eq!(sanitize_provider_url("javascript:alert(1)"), None);
        assert_eq!(
            sanitize_provider_url("https://user:secret@ci.example.invalid/runs/1"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?token=secret"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?%74oken=secret"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?api_key=secret"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?sig=secret"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?AWSAccessKeyId=abc"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?key=abc"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?accessKey=abc"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?secret_key=abc"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?x-amz-signature=abc"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?value=AKIAIOSFODNN7EXAMPLE"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?value=eyJhbGciOiJIUzI1NiJ9"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?pass=secret"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?pwd=secret"),
            None
        );
        assert_eq!(
            sanitize_provider_url(
                "https://ci.example.invalid/runs/1?redirect=//user:pass@evil.example"
            ),
            None
        );
        assert_eq!(
            sanitize_provider_url(
                "https://ci.example.invalid/runs/1?next=https%3A%2F%2Fuser%3Apass%40evil.example"
            ),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/ghp_SECRETTOKENVALUE"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/%67hp_SECRETTOKENVALUE"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/token/abc123"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1;token=secret"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/%2567hp_SECRETTOKENVALUE"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?%2574oken=secret"),
            None
        );
        assert_eq!(
            sanitize_provider_url(
                "https://ci.example.invalid/runs/1?next=https%253A%252F%252Fuser%253Apass%2540evil.example"
            ),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?ghp_SECRETTOKENVALUE=x"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/authorization/abc"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1\\@evil.example"),
            None
        );
        assert_eq!(
            sanitize_provider_url("ftp://ci.example.invalid/runs/1"),
            None
        );
        assert_eq!(sanitize_provider_url("data:text/html,alert(1)"), None);
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1#frag"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1?workflow=deploy.yml"),
            Some("https://ci.example.invalid/runs/1?workflow=deploy.yml".to_owned())
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1#frag"),
            None
        );
        assert_eq!(
            sanitize_provider_url("https://ci.example.invalid/runs/1\nInjected: 1"),
            None
        );
        assert_eq!(
            sanitize_provider_url(&format!("https://ci.example.invalid/{}", "a".repeat(2100))),
            None
        );

        let fake = FakeProvider;
        let req = request(json!({"provider": "fake"}), Some("v1"));
        let other = request(json!({"provider": "fake"}), Some("v1"));
        let dispatch = fake.trigger(&req).await.expect("dispatch");
        assert_eq!(
            dispatch.handle["deployment_id"],
            req.deployment_id.to_string()
        );
        assert_eq!(
            dispatch.handle["environment_id"],
            req.environment_id.to_string()
        );
        assert_eq!(dispatch.handle["dispatched"], true);

        let mut other_dispatch = dispatch.handle.clone();
        other_dispatch["deployment_id"] = json!(other.deployment_id.to_string());
        assert_eq!(
            fake.poll(&req, &other_dispatch).await.err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );
        assert_eq!(
            fake.poll(&req, &json!({})).await.err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );

        let mut handle = dispatch.handle.clone();
        handle["commit_sha"] = json!("f".repeat(40));
        assert_eq!(
            fake.poll(&req, &handle).await.err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );

        let status = json!({
            "status": "completed",
            "conclusion": "success",
            "head_sha": req.commit_sha,
            "version_tag": "v1",
            "html_url": "https://user:secret@ci.example.invalid/runs/1"
        });
        let report = GiteaActionsProvider::parse_status(&req, &status).expect("status report");
        assert_eq!(report.status, ProviderReportedStatus::Succeeded);
        assert_eq!(report.external_run_url, None);
    }

    #[tokio::test]
    async fn missing_run_correlation_fails_closed_and_never_confirms_another_run() {
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([
            (
                "secret://atrium/gitea-token".to_owned(),
                "TEST_GITEA_SECRET_VALUE".to_owned(),
            ),
            (
                "secret://atrium/webhook-hmac".to_owned(),
                "TEST_WEBHOOK_SECRET".to_owned(),
            ),
        ]));
        let gitea_config = json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/orchid",
            "workflow": "deploy.yml",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/gitea-token"
        });
        // A dispatch response without a workflow run id cannot be correlated later.
        let no_id_transport = Arc::new(RecordingTransport::new(vec![response(json!({
            "html_url": "https://gitea.example.invalid/atrium/orchid/actions/runs/1"
        }))]));
        let gitea_no_id = GiteaActionsProvider::new(Some(no_id_transport), Some(resolver.clone()));
        let req = request(gitea_config.clone(), Some("v1.2.3"));
        assert_eq!(
            gitea_no_id.trigger(&req).await.err(),
            Some(ProviderError::Rejected(
                "missing_run_correlation".to_owned()
            ))
        );

        // A dispatched run is correlated by both its run id and exact commit. Older same-commit
        // runs, a mismatched commit under the same run id, and payloads missing the run id are
        // never accepted as confirmation.
        let transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"id": 42})),
            response(json!({
                "workflow_runs": [
                    {"id": 8, "status": "completed", "conclusion": "success", "head_sha": req.commit_sha, "version_tag": "v1.2.3"},
                    {"id": 42, "status": "completed", "conclusion": "success", "head_sha": "f".repeat(40), "version_tag": "v1.2.3"}
                ]
            })),
            response(json!({
                "status": "completed",
                "conclusion": "success",
                "head_sha": req.commit_sha,
                "version_tag": "v1.2.3"
            })),
            response(json!({
                "workflow_runs": [
                    {"status": "completed", "conclusion": "success", "head_sha": req.commit_sha}
                ]
            })),
            response(json!({
                "id": 42,
                "status": "completed",
                "conclusion": "success",
                "head_sha": req.commit_sha,
                "version_tag": "v1.2.3",
                "image_tag": req.image_tag()
            })),
        ]));
        let gitea = GiteaActionsProvider::new(Some(transport), Some(resolver.clone()));
        let dispatch = gitea.trigger(&req).await.expect("trigger");
        assert_eq!(dispatch.handle["run_id"], "42");
        assert_eq!(
            gitea
                .poll(&req, &dispatch.handle)
                .await
                .expect("wrong commit stays pending")
                .status,
            ProviderReportedStatus::Pending
        );
        assert_eq!(
            gitea.poll(&req, &dispatch.handle).await.err(),
            Some(ProviderError::Rejected(
                "missing_run_correlation".to_owned()
            ))
        );
        assert_eq!(
            gitea.poll(&req, &dispatch.handle).await.err(),
            Some(ProviderError::Rejected(
                "missing_run_correlation".to_owned()
            ))
        );
        assert_eq!(
            gitea
                .poll(&req, &dispatch.handle)
                .await
                .expect("bound single status")
                .status,
            ProviderReportedStatus::Succeeded
        );

        // Generic webhook dispatch responses likewise require a run id, and unsafe returned URLs
        // fall back to a sanitized configured URL.
        let webhook_config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://ci.example.invalid/hooks/deploy",
            "status_url": "https://ci.example.invalid/status/1",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/webhook-hmac"
        });
        let no_id_webhook = GenericWebhookProvider::new(
            Some(Arc::new(RecordingTransport::new(vec![response(
                json!({"ok": true}),
            )]))),
            Some(resolver.clone()),
        );
        let webhook_req = request(webhook_config.clone(), Some("v1.2.3"));
        assert_eq!(
            no_id_webhook.trigger(&webhook_req).await.err(),
            Some(ProviderError::Rejected(
                "missing_run_correlation".to_owned()
            ))
        );
        let unsafe_webhook = GenericWebhookProvider::new(
            Some(Arc::new(RecordingTransport::new(vec![response(json!({
                "run_id": "run-9",
                "run_url": "https://user:TEST_WEBHOOK_SECRET@ci.example.invalid/runs/9"
            }))]))),
            Some(resolver.clone()),
        );
        let no_status_config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://ci.example.invalid/hooks/deploy",
            "secret_ref": "secret://atrium/webhook-hmac"
        });
        let no_status_transport = Arc::new(RecordingTransport::new(vec![response(json!({
            "run_id": "run-9"
        }))]));
        let no_status_webhook =
            GenericWebhookProvider::new(Some(no_status_transport.clone()), Some(resolver.clone()));
        let no_status_req = request(no_status_config, Some("v1.2.3"));
        assert_eq!(
            no_status_webhook.trigger(&no_status_req).await.err(),
            Some(ProviderError::InvalidConfig("status_url"))
        );
        assert_eq!(
            no_status_transport.requests().len(),
            0,
            "webhook without a status confirmation path must not dispatch"
        );
        let dispatch = unsafe_webhook.trigger(&webhook_req).await.expect("trigger");
        assert_eq!(
            dispatch.external_run_url.as_deref(),
            Some("https://ci.example.invalid/status/1")
        );
        assert!(
            !dispatch
                .external_run_url
                .unwrap_or_default()
                .contains("TEST_WEBHOOK_SECRET")
        );
        // Credentialed or secret-bearing config URLs are rejected and sanitized.
        let bad_query = request(
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy?token=secret",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
            None,
        );
        assert_eq!(
            unsafe_webhook.build_dispatch(&bad_query).err(),
            Some(ProviderError::InvalidConfig("webhook_url"))
        );
    }

    #[tokio::test]
    async fn generic_webhook_dispatches_signed_request_and_confirms_exact_status() {
        let resolver = Arc::new(MapSecretResolver::new([(
            "secret://atrium/webhook-hmac".to_owned(),
            "TEST_WEBHOOK_SECRET".to_owned(),
        )]));
        let req = request(
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "cancel_url": "https://ci.example.invalid/hooks/cancel",
                "image_repository": "registry.example.invalid/atrium/orchid",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
            Some("v1.2.3"),
        );
        let image = req.image_tag().expect("image");
        let transport = Arc::new(RecordingTransport::new(vec![
            response(
                json!({"run_id": "run-1", "run_url": "https://ci.example.invalid/runs/run-1"}),
            ),
            response(json!({
                "run_id": "run-1",
                "status": "completed",
                "conclusion": "success",
                "head_sha": req.commit_sha,
                "version_tag": "v1.2.3",
                "image_tag": image,
                "html_url": "https://ci.example.invalid/runs/run-1"
            })),
            response(json!({"cancelled": true})),
        ]));
        let webhook = GenericWebhookProvider::new(Some(transport.clone()), Some(resolver));
        let dispatch = webhook.trigger(&req).await.expect("trigger");
        assert_eq!(dispatch.handle["run_id"], "run-1");
        assert!(!dispatch.handle.to_string().contains("TEST_WEBHOOK_SECRET"));
        assert_eq!(
            dispatch.external_run_url.as_deref(),
            Some("https://ci.example.invalid/runs/run-1")
        );
        let report = webhook.poll(&req, &dispatch.handle).await.expect("poll");
        assert_eq!(report.status, ProviderReportedStatus::Succeeded);
        let cancelled = webhook
            .cancel(&req, &dispatch.handle)
            .await
            .expect("cancel");
        assert_eq!(cancelled.status, ProviderReportedStatus::Cancelled);
        let requests = transport.requests();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[0].method, "POST");
        assert_eq!(requests[0].url, "https://ci.example.invalid/hooks/deploy");
        let body = serde_json::to_vec(&requests[0].body).expect("body");
        assert!(verify_signature(
            b"TEST_WEBHOOK_SECRET",
            &body,
            &requests[0].headers["X-Atrium-Signature"]
        ));
        assert_eq!(
            requests[0].headers["X-Atrium-Event"],
            "deployment.requested"
        );
        assert_eq!(requests[1].method, "GET");
        assert_eq!(requests[1].url, "https://ci.example.invalid/status/1");
        assert_eq!(requests[2].url, "https://ci.example.invalid/hooks/cancel");
        assert_eq!(
            requests[2].headers["X-Atrium-Event"],
            "deployment.cancelled"
        );
    }

    #[tokio::test]
    async fn generic_webhook_cancel_requires_confirmation_and_never_terminates_on_pending_or_negative()
     {
        let resolver = Arc::new(MapSecretResolver::new([(
            "secret://atrium/webhook-hmac".to_owned(),
            "TEST_WEBHOOK_SECRET".to_owned(),
        )]));
        let req = request(
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "cancel_url": "https://ci.example.invalid/hooks/cancel",
                "image_repository": "registry.example.invalid/atrium/orchid",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
            Some("v1.2.3"),
        );
        let other_commit = "c".repeat(40);
        let transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"run_id": "run-1"})),
            response(json!({"cancelled": false, "status": "pending"})),
            response(json!({"cancelled": false})),
            // Contradictory status fields.
            response(json!({"cancelled": true, "status": "running"})),
            response(json!({"cancelled": false, "status": "cancelled"})),
            // Mismatched provider identities.
            response(json!({"run_id": "run-other", "cancelled": true})),
            response(json!({"run_id": "run-1", "cancelled": true, "commit_sha": other_commit})),
            response(json!({"run_id": "run-1", "cancelled": true, "tag": "v9.9.9"})),
            response(json!({"run_id": "run-1", "cancelled": true})),
        ]));
        let webhook = GenericWebhookProvider::new(Some(transport.clone()), Some(resolver));
        let dispatch = webhook.trigger(&req).await.expect("trigger");
        let pending = webhook
            .cancel(&req, &dispatch.handle)
            .await
            .expect("pending cancel report");
        assert_eq!(pending.status, ProviderReportedStatus::Pending);
        assert_eq!(pending.error.as_deref(), Some("cancellation_pending"));
        let negative = webhook.cancel(&req, &dispatch.handle).await;
        assert!(
            matches!(negative, Err(ProviderError::Rejected(code)) if code == "provider_cancel_rejected")
        );
        for _ in 0..2 {
            let contradictory = webhook.cancel(&req, &dispatch.handle).await;
            assert!(
                matches!(contradictory, Err(ProviderError::Rejected(code)) if code == "provider_cancel_rejected")
            );
        }
        for _ in 0..3 {
            let mismatched = webhook.cancel(&req, &dispatch.handle).await;
            assert!(
                matches!(mismatched, Err(ProviderError::Rejected(code)) if code == "provider_cancel_identity_mismatch")
            );
        }
        let confirmed = webhook
            .cancel(&req, &dispatch.handle)
            .await
            .expect("confirmed cancel");
        assert_eq!(confirmed.status, ProviderReportedStatus::Cancelled);
        assert_eq!(confirmed.run_id.as_deref(), Some("run-1"));
        let requests = transport.requests();
        assert_eq!(requests.len(), 9);
        for cancel_request in &requests[1..] {
            assert_eq!(cancel_request.method, "POST");
            assert_eq!(
                cancel_request.url,
                "https://ci.example.invalid/hooks/cancel"
            );
            assert_eq!(
                cancel_request.headers["X-Atrium-Event"],
                "deployment.cancelled"
            );
            let body = serde_json::to_vec(&cancel_request.body).expect("body");
            assert!(verify_signature(
                b"TEST_WEBHOOK_SECRET",
                &body,
                &cancel_request.headers["X-Atrium-Signature"]
            ));
            assert!(!cancel_request.url.contains("TEST_WEBHOOK_SECRET"));
        }
    }

    #[tokio::test]
    async fn gitea_transport_errors_fail_closed_without_secret_leak() {
        let resolver = Arc::new(MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )]));
        let req = request(
            json!({
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }),
            None,
        );
        let offline = GiteaActionsProvider::new(None, Some(resolver.clone()));
        assert_eq!(
            offline.trigger(&req).await.err(),
            Some(ProviderError::InvalidConfig("transport"))
        );
        let missing_secret = GiteaActionsProvider::new(
            Some(Arc::new(RecordingTransport::new(vec![]))),
            Some(Arc::new(MapSecretResolver::default())),
        );
        assert_eq!(
            missing_secret.trigger(&req).await.err(),
            Some(ProviderError::InvalidConfig("secret_unavailable"))
        );
        let credential_url = request(
            json!({
                "provider": "gitea_actions",
                "base_url": "https://user:secret@gitea.example.invalid",
                "repository": "atrium/orchid",
                "secret_ref": "secret://atrium/gitea-token"
            }),
            None,
        );
        let provider = GiteaActionsProvider::new(
            Some(Arc::new(RecordingTransport::new(vec![]))),
            Some(resolver),
        );
        assert_eq!(
            provider.trigger(&credential_url).await.err(),
            Some(ProviderError::InvalidConfig("base_url"))
        );
    }

    #[tokio::test]
    async fn orchid_like_gitea_watchtower_fixture_only_rolls_out_exact_commit_tag() {
        let config = json!({
            "provider": "gitea_actions",
            "base_url": "https://git.example.org",
            "repository": "atrium/orchid",
            "workflow": ".gitea/workflows/release.yml",
            "ref": "dev",
            "image_repository": "registry.example.org/orchid/app",
            "secret_ref": "secret://atrium/gitea-token"
        });
        let req = request(config, Some("orchid-2026.12"));
        let provider = GiteaActionsProvider::default();
        let handle = json!({
            "provider": "gitea_actions",
            "image_tag": "registry.example.org/orchid/app:abc123def456",
        });
        assert_eq!(provider.name(), "gitea_actions");
        assert_eq!(
            handle["image_tag"],
            format!("registry.example.org/orchid/app:{}", &req.commit_sha[..12])
        );
        let fixture = WatchtowerAlphaFixture::default();
        assert!(!fixture.rollout(
            "registry.example.org/orchid/app",
            &req.commit_sha,
            "registry.example.org/orchid/app:stale"
        ));
        assert!(fixture.running_commit().is_none());
        assert!(fixture.rollout(
            "registry.example.org/orchid/app",
            &req.commit_sha,
            handle["image_tag"].as_str().expect("image tag")
        ));
        assert_eq!(
            fixture.running_commit().as_deref(),
            Some(req.commit_sha.as_str())
        );
        assert_eq!(
            fixture.running_image_tag().as_deref(),
            handle["image_tag"].as_str()
        );
    }

    #[test]
    fn registry_isolates_fake_provider_and_validates_configuration() {
        let operational = EnvironmentProviderRegistry::default();
        assert!(!operational.fake_enabled());
        assert_eq!(
            operational.for_config(&json!({"provider": "fake"})).err(),
            Some(ProviderError::InvalidConfig("provider"))
        );
        assert_eq!(
            operational.for_config(&json!({})).err(),
            Some(ProviderError::InvalidConfig("provider"))
        );
        assert_eq!(
            operational
                .for_config(&json!({"provider": "unknown"}))
                .err(),
            Some(ProviderError::InvalidConfig("provider"))
        );
        assert_eq!(
            operational
                .for_config(&json!({"provider": "gitea_actions"}))
                .expect("gitea")
                .name(),
            "gitea_actions"
        );
        assert_eq!(
            operational
                .for_config(&json!({"provider": "generic_webhook"}))
                .expect("webhook")
                .name(),
            "generic_webhook"
        );
        let tests = EnvironmentProviderRegistry::with_fake();
        assert!(tests.fake_enabled());
        assert_eq!(
            tests
                .for_config(&json!({"provider": "fake"}))
                .expect("fake")
                .name(),
            "fake"
        );
    }

    fn composition_request(config: Value) -> ProviderCandidateCompositionRequest {
        let project_id = Uuid::now_v7();
        let mut secret_bindings = Vec::new();
        if let Ok(requirements) = provider_secret_binding_requirements(&config) {
            for requirement in requirements {
                secret_bindings.push(ProviderSecretBinding {
                    project_id,
                    provider: requirement.provider,
                    secret_ref: requirement.secret_ref,
                    destination: requirement.destination,
                    authorized_by: Uuid::now_v7(),
                });
            }
        }
        let composition = CandidateCompositionRequest {
            project_id: project_id.to_string(),
            environment_id: Uuid::now_v7().to_string(),
            name: "Composed candidate".to_owned(),
            base_commit: "1".repeat(40),
            tasks: vec![atrium_core::environments::CandidateCompositionTask {
                task_id: Uuid::now_v7().to_string(),
                base_commit: "1".repeat(40),
                head_commit: "2".repeat(40),
                merge_commit: "3".repeat(40),
            }],
        };
        ProviderCandidateCompositionRequest::new(
            project_id,
            "orchid",
            Uuid::now_v7(),
            "beta",
            composition,
            config,
            secret_bindings,
        )
    }

    #[tokio::test]
    async fn candidate_composition_builds_and_tests_selected_tree_with_isolated_bindings() {
        let fake = FakeProvider;
        let fake_request = composition_request(json!({"provider": "fake"}));
        let report = fake
            .compose_candidate(&fake_request)
            .await
            .expect("fake compose");
        assert_eq!(report.status, CandidateCompositionStatus::Succeeded);
        let (expected_commit, expected_tree, expected_artifact) =
            FakeProvider::candidate_identity(&fake_request);
        assert_eq!(
            report.composed_commit_sha.as_deref(),
            Some(expected_commit.as_str())
        );
        assert_eq!(report.tree_sha.as_deref(), Some(expected_tree.as_str()));
        assert_eq!(
            report.artifact_digest.as_deref(),
            Some(expected_artifact.as_str())
        );
        assert_eq!(report.source_commits, vec!["2".repeat(40)]);
        assert_eq!(report.base_commit.as_deref(), Some("1".repeat(40).as_str()));
        assert_eq!(
            report.verified_ancestors,
            vec!["1".repeat(40), "2".repeat(40)]
        );
        assert!(
            report
                .test_summary
                .as_deref()
                .is_some_and(|summary| summary.contains("tested"))
        );
        let validated = atrium_core::environments::validate_candidate_composition_report(
            &fake_request.composition,
            &report,
        )
        .expect("validated fake composition");
        assert_eq!(validated.composed_commit_sha, expected_commit);
        assert_eq!(validated.base_commit, "1".repeat(40));

        for (outcome, expected_status) in [
            ("conflict", CandidateCompositionStatus::Conflict),
            ("tests_failed", CandidateCompositionStatus::TestsFailed),
            ("fail", CandidateCompositionStatus::Failed),
            ("mismatch_sources", CandidateCompositionStatus::Succeeded),
            ("missing_identity", CandidateCompositionStatus::Succeeded),
            ("wrong_base", CandidateCompositionStatus::Succeeded),
            ("missing_base", CandidateCompositionStatus::Succeeded),
            ("unverified_ancestry", CandidateCompositionStatus::Succeeded),
        ] {
            let request = composition_request(json!({
                "provider": "fake",
                "fake_candidate_outcome": outcome
            }));
            let report = fake
                .compose_candidate(&request)
                .await
                .expect("fake outcome");
            assert_eq!(report.status, expected_status, "{outcome}");
            if outcome == "conflict" {
                assert_eq!(
                    report.conflicts,
                    vec!["fake_composition_conflict".to_owned()]
                );
                assert_eq!(
                    atrium_core::environments::validate_candidate_composition_report(
                        &request.composition,
                        &report,
                    ),
                    Err(atrium_core::environments::EnvironmentRuleError::CandidateConflict)
                );
            }
            if outcome == "wrong_base" || outcome == "missing_base" {
                assert_eq!(
                    atrium_core::environments::validate_candidate_composition_report(
                        &request.composition,
                        &report,
                    ),
                    Err(
                        atrium_core::environments::EnvironmentRuleError::CandidateBaselineUnverified
                    ),
                    "{outcome} must fail baseline validation"
                );
            }
            if outcome == "unverified_ancestry" {
                assert_eq!(
                    atrium_core::environments::validate_candidate_composition_report(
                        &request.composition,
                        &report,
                    ),
                    Err(
                        atrium_core::environments::EnvironmentRuleError::CandidateAncestryUnverified
                    ),
                    "{outcome} must fail ancestry validation"
                );
            }
            if outcome == "mismatch_sources" || outcome == "missing_identity" {
                assert!(
                    atrium_core::environments::validate_candidate_composition_report(
                        &request.composition,
                        &report,
                    )
                    .is_err(),
                    "{outcome} must fail server validation"
                );
            }
        }

        // Gitea composition requires an owner-authorized project/destination secret binding and
        // signs the workflow dispatch; it accepts an immediate exact composition report.
        let gitea_config = json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/orchid",
            "workflow": "deploy.yml",
            "candidate_workflow": "candidate.yml",
            "secret_ref": "secret://atrium/gitea-token"
        });
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )]));
        let gitea_request = composition_request(gitea_config.clone());
        let composed = "6".repeat(40);
        let transport = Arc::new(RecordingTransport::new(vec![
            response(json!({
                "id": 7,
                "status": "succeeded",
                "composed_commit_sha": composed,
                "tree_sha": "7".repeat(40),
                "artifact_digest": format!("sha256:{}", "8".repeat(64)),
                "source_commits": ["2".repeat(40)],
                "base_commit": "1".repeat(40),
                "verified_ancestors": ["1".repeat(40), "2".repeat(40)],
                "tests_passed": true,
                "test_summary": "compose workflow tests passed"
            })),
            response(json!({"id": 9})),
            response(json!({
                "workflow_runs": [{
                    "id": 9,
                    "status": "completed",
                    "conclusion": "success",
                    "composed_commit_sha": "a".repeat(40),
                    "tree_sha": "b".repeat(40),
                    "artifact_digest": format!("sha256:{}", "c".repeat(64)),
                    "source_commits": ["2".repeat(40)],
                    "base_commit": "1".repeat(40),
                    "verified_ancestors": ["1".repeat(40), "2".repeat(40)],
                    "tests_passed": true,
                    "test_summary": "polled compose tests passed"
                }]
            })),
        ]));
        let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(resolver.clone()));
        let report = gitea
            .compose_candidate(&gitea_request)
            .await
            .expect("gitea compose");
        assert_eq!(
            report.composed_commit_sha.as_deref(),
            Some(composed.as_str())
        );
        let requests = transport.requests();
        let dispatch = &requests[0];
        assert_eq!(
            dispatch.url,
            "https://gitea.example.invalid/api/v1/repos/atrium/orchid/actions/workflows/candidate.yml/dispatches"
        );
        assert_eq!(
            dispatch.body["inputs"]["candidate_request_digest"],
            gitea_request.request_digest
        );
        let signature = dispatch
            .headers
            .get("X-Atrium-Signature")
            .expect("signature");
        let body_bytes = serde_json::to_vec(&dispatch.body).expect("body");
        assert!(verify_signature(
            b"TEST_GITEA_SECRET_VALUE",
            &body_bytes,
            signature
        ));
        assert!(!format!("{dispatch:?}").contains("TEST_GITEA_SECRET_VALUE"));

        // A binding for another project/destination fails closed before touching the transport.
        let mut unbound = gitea_request.clone();
        unbound.secret_bindings.clear();
        let isolated_transport = Arc::new(RecordingTransport::new(vec![]));
        let isolated_gitea =
            GiteaActionsProvider::new(Some(isolated_transport.clone()), Some(resolver.clone()));
        assert_eq!(
            isolated_gitea.compose_candidate(&unbound).await.err(),
            Some(ProviderError::InvalidConfig("secret_binding_denied"))
        );
        assert_eq!(
            isolated_transport.requests(),
            Vec::<HttpRequestTemplate>::new()
        );

        // Polling path returns the CI-tested composed identity once the run completes.
        let poll_request = composition_request(json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/orchid",
            "workflow": "deploy.yml",
            "candidate_workflow": "candidate.yml",
            "secret_ref": "secret://atrium/gitea-token"
        }));
        let poll_resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )]));
        let poll_transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"id": 9})),
            response(json!({
                "workflow_runs": [{
                    "id": 9,
                    "status": "completed",
                    "conclusion": "success",
                    "composed_commit_sha": "a".repeat(40),
                    "tree_sha": "b".repeat(40),
                    "artifact_digest": format!("sha256:{}", "c".repeat(64)),
                    "source_commits": ["2".repeat(40)],
                    "base_commit": "1".repeat(40),
                    "verified_ancestors": ["1".repeat(40), "2".repeat(40)],
                    "tests_passed": true,
                    "test_summary": "polled compose tests passed"
                }]
            })),
        ]));
        let poll_gitea = GiteaActionsProvider::new(Some(poll_transport), Some(poll_resolver));
        let polled = poll_gitea
            .compose_candidate(&poll_request)
            .await
            .expect("polled compose");
        assert_eq!(
            polled.composed_commit_sha.as_deref(),
            Some("a".repeat(40).as_str())
        );

        // Generic webhook composition uses a signed request and accepts a synchronous exact report.
        let webhook_config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://ci.example.invalid/hooks/compose",
            "status_url": "https://ci.example.invalid/status/compose",
            "secret_ref": "env://ATRIUM_SECRET_WEBHOOK_COMPOSE"
        });
        let webhook_resolver: Arc<dyn ProviderSecretResolver> =
            Arc::new(MapSecretResolver::new([(
                "env://ATRIUM_SECRET_WEBHOOK_COMPOSE".to_owned(),
                "TEST_WEBHOOK_COMPOSE_SECRET".to_owned(),
            )]));
        let webhook_request = composition_request(webhook_config);
        let webhook_transport = Arc::new(RecordingTransport::new(vec![response(json!({
            "status": "succeeded",
            "composed_commit_sha": "d".repeat(40),
            "tree_sha": "e".repeat(40),
            "artifact_digest": format!("sha256:{}", "f".repeat(64)),
            "source_commits": ["2".repeat(40)],
            "base_commit": "1".repeat(40),
            "verified_ancestors": ["1".repeat(40), "2".repeat(40)],
            "tests_passed": true,
            "test_summary": "webhook compose tests passed"
        }))]));
        let webhook =
            GenericWebhookProvider::new(Some(webhook_transport.clone()), Some(webhook_resolver));
        let webhook_report = webhook
            .compose_candidate(&webhook_request)
            .await
            .expect("webhook compose");
        assert_eq!(
            webhook_report.composed_commit_sha.as_deref(),
            Some("d".repeat(40).as_str())
        );
        let webhook_requests = webhook_transport.requests();
        assert_eq!(webhook_requests.len(), 1);
        assert_eq!(webhook_requests[0].body["event"], "candidate.compose");
        assert_eq!(
            webhook_requests[0].body["candidate_request_digest"],
            webhook_request.request_digest
        );
        let webhook_signature = webhook_requests[0]
            .headers
            .get("X-Atrium-Signature")
            .expect("webhook signature");
        let webhook_body = serde_json::to_vec(&webhook_requests[0].body).expect("body");
        assert!(verify_signature(
            b"TEST_WEBHOOK_COMPOSE_SECRET",
            &webhook_body,
            webhook_signature
        ));
    }

    #[tokio::test]
    async fn candidate_composition_pending_missing_confirmation_and_failed_envelope_fail_closed() {
        let composition = CandidateCompositionRequest {
            project_id: Uuid::now_v7().to_string(),
            environment_id: Uuid::now_v7().to_string(),
            name: "Envelope candidate".to_owned(),
            base_commit: "1".repeat(40),
            tasks: vec![atrium_core::environments::CandidateCompositionTask {
                task_id: Uuid::now_v7().to_string(),
                base_commit: "1".repeat(40),
                head_commit: "2".repeat(40),
                merge_commit: "3".repeat(40),
            }],
        };
        let composed = "d".repeat(40);
        let tree = "e".repeat(40);
        let artifact = format!("sha256:{}", "f".repeat(64));
        let success_payload = |tests_passed: Option<bool>, summary: &str| {
            let mut body = json!({
                "status": "succeeded",
                "composed_commit_sha": composed,
                "tree_sha": tree,
                "artifact_digest": artifact,
                "source_commits": ["2".repeat(40)],
                "base_commit": "1".repeat(40),
                "verified_ancestors": ["1".repeat(40), "2".repeat(40)],
                "test_summary": summary,
            });
            if let Some(value) = tests_passed {
                body["tests_passed"] = Value::Bool(value);
            }
            body
        };
        let webhook_config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://ci.example.invalid/hooks/compose",
            "status_url": "https://ci.example.invalid/status/compose",
            "secret_ref": "env://ATRIUM_SECRET_WEBHOOK_COMPOSE"
        });
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([(
            "env://ATRIUM_SECRET_WEBHOOK_COMPOSE".to_owned(),
            "TEST_WEBHOOK_COMPOSE_SECRET".to_owned(),
        )]));
        let request = composition_request(webhook_config);
        let mut direct_request = request.clone();
        direct_request.composition = composition;

        // A pending envelope (even wrapping a complete composition) is never a final report.
        let pending_envelope = json!({
            "status": "pending",
            "composition": success_payload(Some(true), "preliminary")
        });
        assert_eq!(
            parse_candidate_composition_body(&pending_envelope, &direct_request)
                .expect("pending parse"),
            None
        );
        let pending_body = json!({"status": "pending"});
        assert_eq!(
            parse_candidate_composition_body(&pending_body, &direct_request).expect("pending"),
            None
        );

        let missing_confirmation = success_payload(None, "tests ran without confirmation");
        let missing_report =
            parse_candidate_composition_body(&missing_confirmation, &direct_request)
                .expect("missing confirmation parse")
                .expect("report");
        assert_eq!(
            missing_report.status,
            CandidateCompositionStatus::TestsFailed
        );
        assert_eq!(
            missing_report.error.as_deref(),
            Some("candidate_tests_not_confirmed")
        );
        assert_eq!(
            atrium_core::environments::validate_candidate_composition_report(
                &direct_request.composition,
                &missing_report,
            ),
            Err(atrium_core::environments::EnvironmentRuleError::CandidateTestsRequired)
        );

        let failed_envelope = json!({
            "status": "failed",
            "error": "workflow build failed",
            "composition": success_payload(Some(true), "nested success should be ignored")
        });
        let failed_report = parse_candidate_composition_body(&failed_envelope, &direct_request)
            .expect("failed envelope parse")
            .expect("report");
        assert_eq!(failed_report.status, CandidateCompositionStatus::Failed);
        assert_eq!(
            failed_report.error.as_deref(),
            Some("workflow build failed")
        );
        assert_eq!(
            atrium_core::environments::validate_candidate_composition_report(
                &direct_request.composition,
                &failed_report,
            ),
            Err(atrium_core::environments::EnvironmentRuleError::CandidateCompositionFailed)
        );

        let credential_summary = success_payload(
            Some(true),
            "tests passed Authorization: Bearer TEST_SUMMARY_BEARER_SECRET https://ci-user:TEST_SUMMARY_PASSWORD@ci.example.invalid/run",
        );
        let credential_report =
            parse_candidate_composition_body(&credential_summary, &direct_request)
                .expect("credential parse")
                .expect("report");
        assert_eq!(
            credential_report.status,
            CandidateCompositionStatus::Succeeded
        );
        let validated = atrium_core::environments::validate_candidate_composition_report(
            &direct_request.composition,
            &credential_report,
        )
        .expect("validated");
        assert!(
            !validated
                .test_summary
                .contains("TEST_SUMMARY_BEARER_SECRET")
                && !validated.test_summary.contains("TEST_SUMMARY_PASSWORD"),
            "provider summary secret leaked: {}",
            validated.test_summary
        );

        // Adapter path: the webhook adapter must not turn pending/missing/failed envelopes into
        // successful composition reports.
        let transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"status": "pending"})),
            response(success_payload(None, "tests ran without confirmation")),
            response(json!({
                "status": "failed",
                "composition": success_payload(Some(true), "nested")
            })),
        ]));
        let webhook = GenericWebhookProvider::new(Some(transport), Some(resolver));
        let pending = webhook
            .compose_candidate(&request)
            .await
            .expect("pending compose");
        assert_eq!(pending.status, CandidateCompositionStatus::Failed);
        let missing = webhook
            .compose_candidate(&request)
            .await
            .expect("missing confirmation compose");
        assert_eq!(missing.status, CandidateCompositionStatus::TestsFailed);
        let failed = webhook
            .compose_candidate(&request)
            .await
            .expect("failed envelope compose");
        assert_eq!(failed.status, CandidateCompositionStatus::Failed);
        for report in [pending, missing, failed] {
            assert!(
                atrium_core::environments::validate_candidate_composition_report(
                    &request.composition,
                    &report,
                )
                .is_err()
            );
        }
    }

    #[tokio::test]
    async fn candidate_provider_requests_fail_closed_on_unverified_or_noncontiguous_selection() {
        let fake = FakeProvider;
        let mut base = request(json!({"provider": "fake"}), Some("v1"));
        base.source_type = DeploymentSourceType::Candidate;
        base.source_ref = Some("candidate:test".to_owned());
        let valid_facts = ProviderCandidateFacts {
            verified: true,
            selection_contiguous: true,
            head_commit: Some(base.commit_sha.clone()),
            tree_sha: Some("e".repeat(40)),
            artifact_digest: Some(format!("sha256:{}", "d".repeat(64))),
            source_commits: vec!["a".repeat(40)],
        };
        assert_eq!(
            fake.trigger(&base).await.err(),
            Some(ProviderError::Rejected(
                "candidate_verification_missing".to_owned()
            ))
        );
        let mut unverified = base.clone();
        unverified.candidate_facts = Some(ProviderCandidateFacts {
            verified: false,
            ..valid_facts.clone()
        });
        assert_eq!(
            fake.trigger(&unverified).await.err(),
            Some(ProviderError::Rejected("candidate_unverified".to_owned()))
        );
        assert_eq!(
            fake.poll(&unverified, &json!({})).await.err(),
            Some(ProviderError::Rejected("candidate_unverified".to_owned()))
        );
        let mut noncontiguous = base.clone();
        noncontiguous.candidate_facts = Some(ProviderCandidateFacts {
            selection_contiguous: false,
            ..valid_facts.clone()
        });
        assert_eq!(
            fake.trigger(&noncontiguous).await.err(),
            Some(ProviderError::Rejected(
                "candidate_selection_noncontiguous".to_owned()
            ))
        );
        let mut wrong_head = base.clone();
        wrong_head.candidate_facts = Some(ProviderCandidateFacts {
            head_commit: Some("f".repeat(40)),
            ..valid_facts.clone()
        });
        assert_eq!(
            fake.trigger(&wrong_head).await.err(),
            Some(ProviderError::Rejected(
                "candidate_head_mismatch".to_owned()
            ))
        );
        let mut missing_identity = base.clone();
        missing_identity.candidate_facts = Some(ProviderCandidateFacts {
            artifact_digest: None,
            ..valid_facts.clone()
        });
        assert_eq!(
            fake.trigger(&missing_identity).await.err(),
            Some(ProviderError::Rejected(
                "candidate_identity_missing".to_owned()
            ))
        );
        let mut valid = base;
        valid.candidate_facts = Some(valid_facts);
        let dispatch = fake
            .trigger(&valid)
            .await
            .expect("verified candidate dispatch");
        assert_eq!(dispatch.handle["commit_sha"], valid.commit_sha);
        assert_eq!(
            fake.poll(&valid, &dispatch.handle)
                .await
                .expect("poll")
                .status,
            ProviderReportedStatus::Succeeded
        );
        // Operational adapters enforce the same fail-closed validation before any secret/transport.
        let gitea = GiteaActionsProvider::default();
        assert_eq!(
            gitea
                .build_dispatch(&unverified)
                .err()
                .map(|error| error.to_string()),
            Some("provider rejected the request: candidate_unverified".to_owned())
        );
        let webhook = GenericWebhookProvider::default();
        assert_eq!(
            webhook
                .build_dispatch(&noncontiguous)
                .err()
                .map(|error| error.to_string()),
            Some("provider rejected the request: candidate_selection_noncontiguous".to_owned())
        );
    }

    #[tokio::test]
    async fn provider_rollback_dispatches_exact_target_and_watchtower_supersede_rollback_is_exact()
    {
        let resolver = MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )]);
        let transport = Arc::new(RecordingTransport::new(vec![response(json!({"id": 7}))]));
        let provider = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
        let config = json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/orchid",
            "workflow": "deploy.yml",
            "ref": "dev",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/gitea-token"
        });
        let mut rollback_req = request(config, Some("v1.0.0"));
        rollback_req.commit_sha = "c".repeat(40);
        rollback_req.source_type = DeploymentSourceType::Tag;
        rollback_req.source_ref = Some("beta:previous".to_owned());
        let dispatch = provider
            .rollback(&rollback_req, &json!({"run_id": "1"}))
            .await
            .expect("rollback dispatch");
        assert_eq!(dispatch.handle["commit_sha"], rollback_req.commit_sha);
        assert!(
            !dispatch
                .handle
                .to_string()
                .contains("TEST_GITEA_SECRET_VALUE")
        );
        let sent = transport.requests();
        assert_eq!(sent.len(), 1);
        assert_eq!(
            sent[0].body["inputs"]["commit_sha"],
            rollback_req.commit_sha
        );
        assert_eq!(sent[0].body["inputs"]["version_tag"], "v1.0.0");
        let body_bytes = serde_json::to_vec(&sent[0].body).expect("body");
        assert!(verify_signature(
            b"TEST_GITEA_SECRET_VALUE",
            &body_bytes,
            &sent[0].headers["X-Atrium-Signature"]
        ));

        // Superseding rollout only switches on the exact commit-derived image tag; rollback to an
        // older verified tag works, while a stale/mismatched tag is rejected.
        let fixture = WatchtowerAlphaFixture::default();
        let repository = "registry.example.invalid/atrium/orchid";
        let commit_a = "a".repeat(40);
        let commit_b = "b".repeat(40);
        assert!(fixture.rollout(
            repository,
            &commit_a,
            &WatchtowerAlphaFixture::image_tag(repository, &commit_a)
        ));
        assert!(fixture.rollout(
            repository,
            &commit_b,
            &WatchtowerAlphaFixture::image_tag(repository, &commit_b)
        ));
        assert_eq!(fixture.running_commit().as_deref(), Some(commit_b.as_str()));
        assert!(!fixture.rollout(
            repository,
            &commit_a,
            &WatchtowerAlphaFixture::image_tag(repository, &commit_b)
        ));
        assert_eq!(fixture.running_commit().as_deref(), Some(commit_b.as_str()));
        assert!(fixture.rollout(
            repository,
            &commit_a,
            &WatchtowerAlphaFixture::image_tag(repository, &commit_a)
        ));
        assert_eq!(fixture.running_commit().as_deref(), Some(commit_a.as_str()));

        let fake = FakeProvider;
        let fake_req = request(json!({"provider": "fake"}), Some("v2"));
        let fake_dispatch = fake
            .rollback(&fake_req, &json!({}))
            .await
            .expect("fake rollback");
        assert_eq!(fake_dispatch.handle["commit_sha"], fake_req.commit_sha);
        assert_eq!(fake_dispatch.handle["version_tag"], "v2");
    }

    #[test]
    fn webhook_secret_configuration_and_env_resolver_are_fail_closed() {
        assert_eq!(
            env_var_name_for_reference("env://ATRIUM_SECRET_TEST_TOKEN").as_deref(),
            Some("ATRIUM_SECRET_TEST_TOKEN")
        );
        assert_eq!(
            env_var_name_for_reference("env://ATRIUM_REF_TEST_TOKEN").as_deref(),
            Some("ATRIUM_REF_TEST_TOKEN")
        );
        // Arbitrary process variables (database URLs, bootstrap passwords, ...) are never
        // resolvable through a project-controlled secret reference.
        assert_eq!(env_var_name_for_reference("env://DATABASE_URL"), None);
        assert_eq!(
            env_var_name_for_reference("env://ATRIUM_BOOTSTRAP_PASSWORD"),
            None
        );
        assert_eq!(env_var_name_for_reference("env://ATRIUM_PASSWORD"), None);
        assert_eq!(
            env_var_name_for_reference("secret://atrium/gitea-token").as_deref(),
            Some("ATRIUM_SECRET_ATRIUM_GITEA_TOKEN")
        );
        assert_eq!(env_var_name_for_reference("vault://atrium/gitea"), None);
        assert_eq!(env_var_name_for_reference("ghp_raw"), None);
        let req = request(
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
            None,
        );
        let missing = GenericWebhookProvider::new(None, None);
        assert_eq!(
            missing.build_dispatch(&req).err(),
            Some(ProviderError::InvalidConfig("secret_unavailable"))
        );
        let missing_secret = request(
            json!({"provider": "generic_webhook", "webhook_url": "https://ci.example.invalid/hooks/deploy"}),
            None,
        );
        assert_eq!(
            missing.build_dispatch(&missing_secret).err(),
            Some(ProviderError::InvalidConfig("secret_ref"))
        );
        let credential_url = request(
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://user:secret@ci.example.invalid/hooks/deploy",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
            None,
        );
        assert_eq!(
            missing.build_dispatch(&credential_url).err(),
            Some(ProviderError::InvalidConfig("webhook_url"))
        );
    }

    #[tokio::test]
    async fn provider_config_shape_is_whitelisted_and_test_registry_never_resolves_secrets_or_network()
     {
        assert!(
            validate_provider_config_shape(&json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "cancel_url": "https://ci.example.invalid/hooks/cancel",
                "image_repository": "registry.example.invalid/atrium/app",
                "secret_ref": "secret://atrium/webhook-hmac"
            }))
            .is_ok()
        );
        assert_eq!(
            validate_provider_config_shape(&json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "authorization": "opaque"
            }))
            .err(),
            Some(ProviderError::InvalidConfig("unknown_key"))
        );
        assert_eq!(
            validate_provider_config_shape(&json!({
                "provider": "generic_webhook",
                "webhook_url": "https://user:pass@ci.example.invalid/hooks/deploy"
            }))
            .err(),
            Some(ProviderError::InvalidConfig("webhook_url"))
        );
        assert_eq!(
            validate_provider_config_shape(&json!({
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "ref": "main"
            }))
            .err(),
            Some(ProviderError::InvalidConfig("ref"))
        );
        let isolated = EnvironmentProviderRegistry::with_fake();
        assert!(isolated.fake_enabled());
        let gitea = isolated
            .for_config(&json!({"provider": "gitea_actions"}))
            .expect("gitea adapter");
        let webhook = isolated
            .for_config(&json!({"provider": "generic_webhook"}))
            .expect("webhook adapter");
        let gitea_req = request(
            json!({
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "secret_ref": "secret://atrium/gitea-token"
            }),
            None,
        );
        assert_eq!(
            gitea.trigger(&gitea_req).await.err(),
            Some(ProviderError::InvalidConfig("transport"))
        );
        let webhook_req = request(
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
            None,
        );
        assert_eq!(
            webhook.trigger(&webhook_req).await.err(),
            Some(ProviderError::InvalidConfig("transport"))
        );
        assert_eq!(
            validate_provider_config_shape(&json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy"
            }))
            .err(),
            Some(ProviderError::InvalidConfig("status_url"))
        );
        assert_eq!(
            GenericWebhookProvider::new(None, None)
                .build_dispatch(&webhook_req)
                .err(),
            Some(ProviderError::InvalidConfig("secret_unavailable"))
        );
    }

    #[tokio::test]
    async fn provider_credentials_never_follow_reconfigured_or_tampered_destinations() {
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([
            (
                "secret://atrium/gitea-token".to_owned(),
                "TEST_GITEA_SECRET_VALUE".to_owned(),
            ),
            (
                "secret://atrium/webhook-hmac".to_owned(),
                "TEST_WEBHOOK_SECRET".to_owned(),
            ),
        ]));

        // Gitea: reconfigure base URL/repository after dispatch -> poll/cancel must fail closed
        // before resolving or sending the Authorization token to the new destination.
        let gitea_transport = Arc::new(RecordingTransport::new(vec![response(json!({"id": 42}))]));
        let gitea =
            GiteaActionsProvider::new(Some(gitea_transport.clone()), Some(resolver.clone()));
        let gitea_config = json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea-a.example.invalid",
            "repository": "atrium/orchid",
            "workflow": "deploy.yml",
            "ref": "dev",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/gitea-token"
        });
        let gitea_req = request(gitea_config, Some("v1.2.3"));
        let dispatch = gitea.trigger(&gitea_req).await.expect("gitea dispatch");
        let sent = gitea_transport.requests();
        assert_eq!(sent.len(), 1);
        let debug_request = format!("{:?}", sent[0]);
        assert!(!debug_request.contains("TEST_GITEA_SECRET_VALUE"));
        assert!(debug_request.contains("[redacted]"));

        let mut reconfigured = gitea_req.clone();
        reconfigured.provider_config = json!({
            "provider": "gitea_actions",
            "base_url": "https://attacker.example.invalid",
            "repository": "atrium/other",
            "workflow": "deploy.yml",
            "ref": "dev",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/gitea-token"
        });
        assert_eq!(
            gitea.poll(&reconfigured, &dispatch.handle).await.err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );
        assert_eq!(
            gitea.cancel(&reconfigured, &dispatch.handle).await.err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );

        let mut tampered_handle = dispatch.handle.clone();
        tampered_handle["base_url"] = json!("https://attacker.example.invalid");
        assert_eq!(
            gitea.poll(&gitea_req, &tampered_handle).await.err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );
        assert_eq!(
            gitea.cancel(&gitea_req, &tampered_handle).await.err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );
        let mut tampered_status_url = dispatch.handle.clone();
        tampered_status_url["status_url"] =
            json!("https://attacker.example.invalid/api/runs?limit=20");
        assert_eq!(
            gitea.poll(&gitea_req, &tampered_status_url).await.err(),
            Some(ProviderError::InvalidConfig("status_url"))
        );
        assert_eq!(
            gitea.cancel(&gitea_req, &tampered_status_url).await.err(),
            Some(ProviderError::InvalidConfig("status_url"))
        );
        assert_eq!(
            gitea_transport.requests().len(),
            1,
            "no extra authenticated request may be sent after destination mismatch"
        );

        // Generic webhook: reconfigure trigger/status/cancel URLs after dispatch -> poll/cancel
        // must fail closed without sending a signed request to the new destination.
        let webhook_transport = Arc::new(RecordingTransport::new(vec![response(json!({
            "run_id": "run-1",
            "run_url": "https://ci-a.example.invalid/runs/run-1"
        }))]));
        let webhook = GenericWebhookProvider::new(Some(webhook_transport.clone()), Some(resolver));
        let webhook_config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://ci-a.example.invalid/hooks/deploy",
            "status_url": "https://ci-a.example.invalid/status/1",
            "cancel_url": "https://ci-a.example.invalid/hooks/cancel",
            "secret_ref": "secret://atrium/webhook-hmac"
        });
        let webhook_req = request(webhook_config, Some("v1.2.3"));
        let dispatch = webhook
            .trigger(&webhook_req)
            .await
            .expect("webhook dispatch");
        assert_eq!(webhook_transport.requests().len(), 1);

        let mut reconfigured = webhook_req.clone();
        reconfigured.provider_config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://attacker.example.invalid/hooks/deploy",
            "status_url": "https://attacker.example.invalid/status/1",
            "cancel_url": "https://attacker.example.invalid/hooks/cancel",
            "secret_ref": "secret://atrium/webhook-hmac"
        });
        assert_eq!(
            webhook.poll(&reconfigured, &dispatch.handle).await.err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );
        assert_eq!(
            webhook.cancel(&reconfigured, &dispatch.handle).await.err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );

        let mut tampered_handle = dispatch.handle.clone();
        tampered_handle["status_url"] = json!("https://attacker.example.invalid/status/1");
        assert_eq!(
            webhook.poll(&webhook_req, &tampered_handle).await.err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );
        let mut tampered_cancel = dispatch.handle.clone();
        tampered_cancel["cancel_url"] = json!("https://attacker.example.invalid/hooks/cancel");
        assert_eq!(
            webhook.cancel(&webhook_req, &tampered_cancel).await.err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );
        assert_eq!(
            webhook_transport.requests().len(),
            1,
            "no extra signed request may be sent after destination mismatch"
        );
    }

    #[tokio::test]
    async fn provider_secret_bindings_are_scoped_to_authorized_project_and_destination() {
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([
            (
                "secret://atrium/gitea-token".to_owned(),
                "TEST_GITEA_SECRET_VALUE".to_owned(),
            ),
            (
                "secret://atrium/webhook-hmac".to_owned(),
                "TEST_WEBHOOK_SECRET".to_owned(),
            ),
        ]));
        let gitea_config = json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/authorized",
            "workflow": "deploy.yml",
            "secret_ref": "secret://atrium/gitea-token"
        });
        let requirements =
            provider_secret_binding_requirements(&gitea_config).expect("gitea requirements");
        assert_eq!(requirements.len(), 1);
        assert_eq!(requirements[0].provider, "gitea_actions");
        assert_eq!(
            requirements[0].destination,
            "https://gitea.example.invalid/atrium/authorized"
        );

        let gitea_transport = Arc::new(RecordingTransport::new(vec![]));
        let gitea =
            GiteaActionsProvider::new(Some(gitea_transport.clone()), Some(resolver.clone()));
        let mut gitea_req = request(gitea_config.clone(), None);
        assert_eq!(gitea_req.secret_bindings.len(), 1);

        // Wrong project id: an owner-authorized binding for project A cannot be reused by B.
        let mut wrong_project = gitea_req.clone();
        wrong_project.project_id = Uuid::now_v7();
        assert_eq!(
            gitea.trigger(&wrong_project).await.err(),
            Some(ProviderError::InvalidConfig("secret_binding_denied"))
        );
        // Wrong destination: the same ref may not be sent to another repository/host.
        let mut wrong_destination = gitea_req.clone();
        wrong_destination.secret_bindings[0].destination =
            "https://attacker.example.invalid/atrium/authorized".to_owned();
        assert_eq!(
            gitea.trigger(&wrong_destination).await.err(),
            Some(ProviderError::InvalidConfig("secret_binding_denied"))
        );
        // Missing binding entirely fails closed before the transport is touched.
        gitea_req.secret_bindings.clear();
        assert_eq!(
            gitea.trigger(&gitea_req).await.err(),
            Some(ProviderError::InvalidConfig("secret_binding_denied"))
        );
        assert_eq!(
            gitea_transport.requests().len(),
            0,
            "unbound secrets must never reach the isolated transport"
        );

        let webhook_config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://ci.example.invalid/hooks/deploy",
            "status_url": "https://ci.example.invalid/status/1",
            "cancel_url": "https://ci.example.invalid/hooks/cancel",
            "secret_ref": "secret://atrium/webhook-hmac"
        });
        let webhook_requirements =
            provider_secret_binding_requirements(&webhook_config).expect("webhook requirements");
        assert_eq!(webhook_requirements.len(), 3);
        let webhook_transport = Arc::new(RecordingTransport::new(vec![]));
        let webhook = GenericWebhookProvider::new(Some(webhook_transport.clone()), Some(resolver));
        let mut webhook_req = request(webhook_config, None);
        // Drop the status_url destination binding: the trigger still requires every destination
        // in the config to be authorized, so the request fails before transport.
        webhook_req
            .secret_bindings
            .retain(|binding| binding.destination != "https://ci.example.invalid/status/1");
        assert_eq!(
            webhook.trigger(&webhook_req).await.err(),
            Some(ProviderError::InvalidConfig("secret_binding_denied"))
        );
        assert_eq!(
            webhook_transport.requests().len(),
            0,
            "unbound webhook secret must never reach the isolated transport"
        );
    }

    #[tokio::test]
    async fn conflicting_url_aliases_with_owner_bound_secret_never_dispatch() {
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([
            (
                "secret://atrium/gitea-token".to_owned(),
                "TEST_GITEA_SECRET_VALUE".to_owned(),
            ),
            (
                "secret://atrium/webhook-hmac".to_owned(),
                "TEST_WEBHOOK_SECRET".to_owned(),
            ),
        ]));
        let project_id = Uuid::now_v7();
        let authorized_by = Uuid::now_v7();
        let gitea_transport = Arc::new(RecordingTransport::new(vec![]));
        let gitea =
            GiteaActionsProvider::new(Some(gitea_transport.clone()), Some(resolver.clone()));
        let gitea_configs = [
            json!({
                "provider": "gitea_actions",
                "base_url": "https://unauthorized.example.invalid",
                "gitea_url": "https://authorized.example.invalid",
                "repository": "atrium/authorized",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }),
            json!({
                "provider": "gitea_actions",
                "base_url": "https://authorized.example.invalid",
                "gitea_url": "https://unauthorized.example.invalid",
                "repository": "atrium/authorized",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }),
        ];
        for config in gitea_configs {
            assert_eq!(
                provider_secret_binding_requirements(&config).err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            assert_eq!(
                validate_provider_config_shape(&config).err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            let mut req = request(config, Some("v1"));
            req.project_id = project_id;
            req.secret_bindings = vec![ProviderSecretBinding {
                project_id,
                provider: "gitea_actions".to_owned(),
                secret_ref: "secret://atrium/gitea-token".to_owned(),
                destination: "https://authorized.example.invalid/atrium/authorized".to_owned(),
                authorized_by,
            }];
            assert_eq!(
                gitea.trigger(&req).await.err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            assert_eq!(
                gitea.build_dispatch(&req).err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
        }
        // Differently-cased alias keys are not silently ignored: config shape rejects unknown key
        // spellings, alias resolution fails closed, and no secret-bearing request is sent.
        let gitea_case_variant = json!({
            "provider": "gitea_actions",
            "base_url": "https://authorized.example.invalid",
            "Gitea_Url": "https://unauthorized.example.invalid",
            "repository": "atrium/authorized",
            "workflow": "deploy.yml",
            "secret_ref": "secret://atrium/gitea-token"
        });
        assert_eq!(
            provider_secret_binding_requirements(&gitea_case_variant).err(),
            Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
        );
        assert_eq!(
            validate_provider_config_shape(&gitea_case_variant).err(),
            Some(ProviderError::InvalidConfig("unknown_key"))
        );
        let mut gitea_case_req = request(gitea_case_variant, Some("v1"));
        gitea_case_req.project_id = project_id;
        gitea_case_req.secret_bindings = vec![ProviderSecretBinding {
            project_id,
            provider: "gitea_actions".to_owned(),
            secret_ref: "secret://atrium/gitea-token".to_owned(),
            destination: "https://authorized.example.invalid/atrium/authorized".to_owned(),
            authorized_by,
        }];
        assert_eq!(
            gitea.trigger(&gitea_case_req).await.err(),
            Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
        );
        assert_eq!(
            gitea.build_dispatch(&gitea_case_req).err(),
            Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
        );
        assert_eq!(
            gitea_transport.requests().len(),
            0,
            "mixed-case conflicting URL aliases must never send the owner-bound secret"
        );
        // Identical aliases (ignoring a trailing slash) still resolve to one destination.
        let identical_aliases = json!({
            "provider": "gitea_actions",
            "base_url": "https://authorized.example.invalid",
            "gitea_url": "https://authorized.example.invalid/",
            "repository": "atrium/authorized",
            "workflow": "deploy.yml",
            "secret_ref": "secret://atrium/gitea-token"
        });
        assert!(provider_secret_binding_requirements(&identical_aliases).is_ok());
        assert!(validate_provider_config_shape(&identical_aliases).is_ok());
        assert_eq!(
            gitea_transport.requests().len(),
            0,
            "conflicting URL aliases must never send the owner-bound secret"
        );

        // Dispatch once to the owner-authorized destination, then attempt poll/cancel/compose with
        // conflicting aliases that still include that authorized destination. No operation may
        // follow the unauthorized alias or send any additional authenticated request.
        let gitea_dispatch_transport =
            Arc::new(RecordingTransport::new(vec![response(json!({"id": 11}))]));
        let gitea_dispatch = GiteaActionsProvider::new(
            Some(gitea_dispatch_transport.clone()),
            Some(resolver.clone()),
        );
        let authorized_gitea_config = json!({
            "provider": "gitea_actions",
            "base_url": "https://authorized.example.invalid",
            "gitea_url": "https://authorized.example.invalid/",
            "repository": "atrium/authorized",
            "workflow": "deploy.yml",
            "secret_ref": "secret://atrium/gitea-token"
        });
        let mut authorized_gitea_req = request(authorized_gitea_config, Some("v1"));
        authorized_gitea_req.project_id = project_id;
        authorized_gitea_req.secret_bindings = vec![ProviderSecretBinding {
            project_id,
            provider: "gitea_actions".to_owned(),
            secret_ref: "secret://atrium/gitea-token".to_owned(),
            destination: "https://authorized.example.invalid/atrium/authorized".to_owned(),
            authorized_by,
        }];
        let gitea_dispatch_handle = gitea_dispatch
            .trigger(&authorized_gitea_req)
            .await
            .expect("authorized gitea dispatch")
            .handle;
        assert_eq!(gitea_dispatch_transport.requests().len(), 1);
        for conflicting_config in [
            json!({
                "provider": "gitea_actions",
                "base_url": "https://unauthorized.example.invalid",
                "gitea_url": "https://authorized.example.invalid",
                "repository": "atrium/authorized",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }),
            json!({
                "provider": "gitea_actions",
                "base_url": "https://authorized.example.invalid",
                "gitea_url": "https://unauthorized.example.invalid",
                "repository": "atrium/authorized",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }),
            json!({
                "provider": "gitea_actions",
                "base_url": "https://authorized.example.invalid",
                "Gitea_Url": "https://unauthorized.example.invalid",
                "repository": "atrium/authorized",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }),
            json!({
                "provider": "gitea_actions",
                "BASE_URL": "https://unauthorized.example.invalid",
                "gitea_url": "https://authorized.example.invalid",
                "repository": "atrium/authorized",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }),
        ] {
            let mut conflicting_req = authorized_gitea_req.clone();
            conflicting_req.provider_config = conflicting_config;
            assert_eq!(
                gitea_dispatch
                    .poll(&conflicting_req, &gitea_dispatch_handle)
                    .await
                    .err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            assert_eq!(
                gitea_dispatch
                    .cancel(&conflicting_req, &gitea_dispatch_handle)
                    .await
                    .err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            let compose = ProviderCandidateCompositionRequest::new(
                project_id,
                "orchid",
                Uuid::now_v7(),
                "beta",
                CandidateCompositionRequest {
                    project_id: project_id.to_string(),
                    environment_id: Uuid::now_v7().to_string(),
                    name: "Compose".to_owned(),
                    base_commit: "1".repeat(40),
                    tasks: vec![atrium_core::environments::CandidateCompositionTask {
                        task_id: Uuid::now_v7().to_string(),
                        base_commit: "1".repeat(40),
                        head_commit: "2".repeat(40),
                        merge_commit: "3".repeat(40),
                    }],
                },
                conflicting_req.provider_config.clone(),
                conflicting_req.secret_bindings.clone(),
            );
            assert_eq!(
                gitea_dispatch.compose_candidate(&compose).await.err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
        }
        let gitea_sent = gitea_dispatch_transport.requests();
        assert_eq!(
            gitea_sent.len(),
            1,
            "conflicting alias poll/cancel/compose must never send additional requests"
        );
        assert!(gitea_sent.iter().all(|sent| {
            sent.url.starts_with("https://authorized.example.invalid/")
                && !sent.url.contains("unauthorized.example.invalid")
        }));

        let webhook_transport = Arc::new(RecordingTransport::new(vec![]));
        let webhook =
            GenericWebhookProvider::new(Some(webhook_transport.clone()), Some(resolver.clone()));
        let webhook_configs = [
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://unauthorized.example.invalid/hooks/deploy",
                "url": "https://authorized.example.invalid/hooks/deploy",
                "status_url": "https://authorized.example.invalid/status/1",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://authorized.example.invalid/hooks/deploy",
                "url": "https://unauthorized.example.invalid/hooks/deploy",
                "status_url": "https://authorized.example.invalid/status/1",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
        ];
        for config in &webhook_configs {
            assert_eq!(
                provider_secret_binding_requirements(config).err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            assert_eq!(
                validate_provider_config_shape(config).err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            let mut req = request(config.clone(), None);
            req.project_id = project_id;
            req.secret_bindings = vec![ProviderSecretBinding {
                project_id,
                provider: "generic_webhook".to_owned(),
                secret_ref: "secret://atrium/webhook-hmac".to_owned(),
                destination: "https://authorized.example.invalid/hooks/deploy".to_owned(),
                authorized_by,
            }];
            assert_eq!(
                webhook.trigger(&req).await.err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            assert_eq!(
                build_webhook_request(&req, "deployment.cancelled", Some(resolver.as_ref()), true)
                    .err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            let compose = ProviderCandidateCompositionRequest::new(
                project_id,
                "orchid",
                Uuid::now_v7(),
                "beta",
                CandidateCompositionRequest {
                    project_id: project_id.to_string(),
                    environment_id: Uuid::now_v7().to_string(),
                    name: "Compose".to_owned(),
                    base_commit: "1".repeat(40),
                    tasks: vec![atrium_core::environments::CandidateCompositionTask {
                        task_id: Uuid::now_v7().to_string(),
                        base_commit: "1".repeat(40),
                        head_commit: "2".repeat(40),
                        merge_commit: "3".repeat(40),
                    }],
                },
                config.clone(),
                req.secret_bindings.clone(),
            );
            assert_eq!(
                webhook.compose_candidate(&compose).await.err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
        }
        for config in [
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://authorized.example.invalid/hooks/deploy",
                "URL": "https://unauthorized.example.invalid/hooks/deploy",
                "status_url": "https://authorized.example.invalid/status/1",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://authorized.example.invalid/hooks/deploy",
                "status_url": "https://authorized.example.invalid/status/1",
                "STATUS_URL": "https://unauthorized.example.invalid/status/2",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://authorized.example.invalid/hooks/deploy",
                "status_url": "https://authorized.example.invalid/status/1",
                "cancel_url": "https://authorized.example.invalid/hooks/cancel",
                "CANCEL_URL": "https://unauthorized.example.invalid/hooks/cancel",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
        ] {
            assert_eq!(
                provider_secret_binding_requirements(&config).err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            assert_eq!(
                validate_provider_config_shape(&config).err(),
                Some(ProviderError::InvalidConfig("unknown_key"))
            );
            let mut req = request(config, None);
            req.project_id = project_id;
            req.secret_bindings = vec![
                ProviderSecretBinding {
                    project_id,
                    provider: "generic_webhook".to_owned(),
                    secret_ref: "secret://atrium/webhook-hmac".to_owned(),
                    destination: "https://authorized.example.invalid/hooks/deploy".to_owned(),
                    authorized_by,
                },
                ProviderSecretBinding {
                    project_id,
                    provider: "generic_webhook".to_owned(),
                    secret_ref: "secret://atrium/webhook-hmac".to_owned(),
                    destination: "https://authorized.example.invalid/status/1".to_owned(),
                    authorized_by,
                },
            ];
            assert_eq!(
                webhook.trigger(&req).await.err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            assert_eq!(
                build_webhook_request(&req, "deployment.cancelled", Some(resolver.as_ref()), true)
                    .err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
        }
        assert_eq!(
            webhook_transport.requests().len(),
            0,
            "conflicting webhook URL aliases must never send the owner-bound secret"
        );

        let webhook_dispatch_transport = Arc::new(RecordingTransport::new(vec![response(
            json!({"run_id": "run-1"}),
        )]));
        let webhook_dispatch = GenericWebhookProvider::new(
            Some(webhook_dispatch_transport.clone()),
            Some(resolver.clone()),
        );
        let authorized_webhook_config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://authorized.example.invalid/hooks/deploy",
            "url": "https://authorized.example.invalid/hooks/deploy/",
            "status_url": "https://authorized.example.invalid/status/1",
            "secret_ref": "secret://atrium/webhook-hmac"
        });
        let mut authorized_webhook_req = request(authorized_webhook_config, None);
        authorized_webhook_req.project_id = project_id;
        authorized_webhook_req.secret_bindings = vec![
            ProviderSecretBinding {
                project_id,
                provider: "generic_webhook".to_owned(),
                secret_ref: "secret://atrium/webhook-hmac".to_owned(),
                destination: "https://authorized.example.invalid/hooks/deploy".to_owned(),
                authorized_by,
            },
            ProviderSecretBinding {
                project_id,
                provider: "generic_webhook".to_owned(),
                secret_ref: "secret://atrium/webhook-hmac".to_owned(),
                destination: "https://authorized.example.invalid/status/1".to_owned(),
                authorized_by,
            },
        ];
        let webhook_dispatch_handle = webhook_dispatch
            .trigger(&authorized_webhook_req)
            .await
            .expect("authorized webhook dispatch")
            .handle;
        assert_eq!(webhook_dispatch_transport.requests().len(), 1);
        let mut webhook_post_dispatch_configs = webhook_configs.to_vec();
        webhook_post_dispatch_configs.extend([
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://authorized.example.invalid/hooks/deploy",
                "URL": "https://unauthorized.example.invalid/hooks/deploy",
                "status_url": "https://authorized.example.invalid/status/1",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://authorized.example.invalid/hooks/deploy",
                "status_url": "https://authorized.example.invalid/status/1",
                "STATUS_URL": "https://unauthorized.example.invalid/status/2",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://authorized.example.invalid/hooks/deploy",
                "status_url": "https://authorized.example.invalid/status/1",
                "cancel_url": "https://authorized.example.invalid/hooks/cancel",
                "CANCEL_URL": "https://unauthorized.example.invalid/hooks/cancel",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
        ]);
        for config in &webhook_post_dispatch_configs {
            let mut conflicting_req = authorized_webhook_req.clone();
            conflicting_req.provider_config = config.clone();
            assert_eq!(
                webhook_dispatch
                    .poll(&conflicting_req, &webhook_dispatch_handle)
                    .await
                    .err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            assert_eq!(
                webhook_dispatch
                    .cancel(&conflicting_req, &webhook_dispatch_handle)
                    .await
                    .err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
            let compose = ProviderCandidateCompositionRequest::new(
                project_id,
                "orchid",
                Uuid::now_v7(),
                "beta",
                CandidateCompositionRequest {
                    project_id: project_id.to_string(),
                    environment_id: Uuid::now_v7().to_string(),
                    name: "Compose".to_owned(),
                    base_commit: "1".repeat(40),
                    tasks: vec![atrium_core::environments::CandidateCompositionTask {
                        task_id: Uuid::now_v7().to_string(),
                        base_commit: "1".repeat(40),
                        head_commit: "2".repeat(40),
                        merge_commit: "3".repeat(40),
                    }],
                },
                config.clone(),
                conflicting_req.secret_bindings.clone(),
            );
            assert_eq!(
                webhook_dispatch.compose_candidate(&compose).await.err(),
                Some(ProviderError::InvalidConfig("conflicting_url_aliases"))
            );
        }
        let webhook_sent = webhook_dispatch_transport.requests();
        assert_eq!(
            webhook_sent.len(),
            1,
            "conflicting webhook alias poll/cancel/compose must never send additional requests"
        );
        assert!(webhook_sent.iter().all(|sent| {
            sent.url.starts_with("https://authorized.example.invalid/")
                && !sent.url.contains("unauthorized.example.invalid")
        }));
    }

    #[tokio::test]
    async fn operational_dispatch_payloads_bind_immutable_artifact_and_reject_missing_identity() {
        let expected_digest = format!("sha256:{}", "d".repeat(64));
        let other_digest = format!("sha256:{}", "f".repeat(64));
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([
            (
                "secret://atrium/gitea-token".to_owned(),
                "TEST_GITEA_SECRET_VALUE".to_owned(),
            ),
            (
                "secret://atrium/webhook-hmac".to_owned(),
                "TEST_WEBHOOK_SECRET".to_owned(),
            ),
        ]));
        let gitea_config = json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/orchid",
            "workflow": "deploy.yml",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/gitea-token"
        });
        let gitea_transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"id": 7})),
            response(json!({"id": 8})),
            response(json!({"id": 9})),
        ]));
        let gitea =
            GiteaActionsProvider::new(Some(gitea_transport.clone()), Some(resolver.clone()));
        for lane in ["beta", "production", "rollback"] {
            let req =
                candidate_lane_request_with_config(lane, &expected_digest, gitea_config.clone());
            let dispatch = gitea.trigger(&req).await.expect("gitea lane dispatch");
            assert_eq!(
                dispatch.handle["artifact_digest"].as_str(),
                Some(expected_digest.as_str()),
                "{lane} handle must persist the approved artifact digest"
            );
            let sent = gitea_transport.requests();
            let last = sent.last().expect("gitea outbound request");
            assert_eq!(
                last.body["inputs"]["artifact_digest"], expected_digest,
                "{lane}"
            );
            assert_eq!(last.body["inputs"]["tree_sha"], "e".repeat(40), "{lane}");
            assert_eq!(
                last.body["inputs"]["source_commits"],
                "b".repeat(40),
                "{lane}"
            );
            assert_eq!(last.body["inputs"]["commit_sha"], req.commit_sha, "{lane}");
            assert_eq!(last.body["inputs"]["version_tag"], "v1.2.3", "{lane}");
            assert_eq!(
                last.body["inputs"]["image_tag"],
                req.image_tag().unwrap(),
                "{lane}"
            );
            assert!(
                !last.body.to_string().contains("TEST_GITEA_SECRET_VALUE"),
                "{lane} payload must never include the resolved secret"
            );
        }

        let webhook_config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://ci.example.invalid/hooks/deploy",
            "status_url": "https://ci.example.invalid/status/1",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/webhook-hmac"
        });
        let webhook_transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"run_id": "run-1"})),
            response(json!({"run_id": "run-2"})),
            response(json!({"run_id": "run-3"})),
        ]));
        let webhook =
            GenericWebhookProvider::new(Some(webhook_transport.clone()), Some(resolver.clone()));
        for lane in ["beta", "production", "rollback"] {
            let req =
                candidate_lane_request_with_config(lane, &expected_digest, webhook_config.clone());
            let dispatch = webhook.trigger(&req).await.expect("webhook lane dispatch");
            assert_eq!(
                dispatch.handle["artifact_digest"].as_str(),
                Some(expected_digest.as_str()),
                "{lane} webhook handle must persist the approved artifact digest"
            );
            let sent = webhook_transport.requests();
            let last = sent.last().expect("webhook outbound request");
            assert_eq!(last.body["artifact_digest"], expected_digest, "{lane}");
            assert_eq!(last.body["tree_sha"], "e".repeat(40), "{lane}");
            assert_eq!(
                last.body["source_commits"],
                json!(["b".repeat(40)]),
                "{lane}"
            );
            assert_eq!(last.body["commit_sha"], req.commit_sha, "{lane}");
            assert_eq!(last.body["version_tag"], "v1.2.3", "{lane}");
            assert_eq!(last.body["image_tag"], req.image_tag().unwrap(), "{lane}");
            assert!(
                !last.body.to_string().contains("TEST_WEBHOOK_SECRET"),
                "{lane} payload must never include the resolved secret"
            );
        }

        // Missing candidate identity (no facts or missing/mismatched digest) for beta, production
        // and rollback must fail closed before any outbound request for both operational adapters.
        let blocked_gitea_transport = Arc::new(RecordingTransport::new(vec![]));
        let blocked_gitea = GiteaActionsProvider::new(
            Some(blocked_gitea_transport.clone()),
            Some(resolver.clone()),
        );
        let blocked_webhook_transport = Arc::new(RecordingTransport::new(vec![]));
        let blocked_webhook = GenericWebhookProvider::new(
            Some(blocked_webhook_transport.clone()),
            Some(resolver.clone()),
        );
        for lane in ["beta", "production", "rollback"] {
            let missing_code = if lane == "beta" {
                "candidate_verification_missing"
            } else {
                "candidate_identity_missing"
            };
            let mut no_facts =
                candidate_lane_request_with_config(lane, &expected_digest, gitea_config.clone());
            no_facts.candidate_facts = None;
            assert_eq!(
                validate_provider_request(&no_facts).err(),
                Some(ProviderError::Rejected(missing_code.to_owned())),
                "{lane} missing facts"
            );
            assert_eq!(
                blocked_gitea.trigger(&no_facts).await.err(),
                Some(ProviderError::Rejected(missing_code.to_owned())),
                "{lane} gitea trigger"
            );
            assert_eq!(
                blocked_gitea.rollback(&no_facts, &json!({})).await.err(),
                Some(ProviderError::Rejected(missing_code.to_owned())),
                "{lane} gitea rollback"
            );
            let mut no_digest = no_facts.clone();
            no_digest.candidate_facts = Some(ProviderCandidateFacts {
                verified: true,
                selection_contiguous: true,
                head_commit: Some(no_digest.commit_sha.clone()),
                tree_sha: Some("e".repeat(40)),
                artifact_digest: None,
                source_commits: vec!["b".repeat(40)],
            });
            assert_eq!(
                validate_provider_request(&no_digest).err(),
                Some(ProviderError::Rejected(
                    "candidate_identity_missing".to_owned()
                )),
                "{lane} missing digest"
            );
            let mut webhook_no_facts =
                candidate_lane_request_with_config(lane, &expected_digest, webhook_config.clone());
            webhook_no_facts.candidate_facts = None;
            assert_eq!(
                blocked_webhook.trigger(&webhook_no_facts).await.err(),
                Some(ProviderError::Rejected(missing_code.to_owned())),
                "{lane} webhook trigger"
            );
            assert_eq!(
                blocked_webhook
                    .rollback(&webhook_no_facts, &json!({}))
                    .await
                    .err(),
                Some(ProviderError::Rejected(missing_code.to_owned())),
                "{lane} webhook rollback"
            );
        }
        assert_eq!(
            blocked_gitea_transport.requests().len(),
            0,
            "blocked gitea requests must never reach the transport"
        );
        assert_eq!(
            blocked_webhook_transport.requests().len(),
            0,
            "blocked webhook requests must never reach the transport"
        );

        // A mismatched digest is not a missing identity; the adapter still refuses to dispatch it
        // when the immutable approved artifact digest is tampered before deployment.
        let mut tampered = candidate_lane_request("production", &expected_digest);
        if let Some(facts) = tampered.candidate_facts.as_mut() {
            facts.artifact_digest = Some(other_digest);
        }
        let tampered_status = GiteaActionsProvider::parse_status(
            &tampered,
            &json!({
                "status": "completed",
                "conclusion": "success",
                "head_sha": tampered.commit_sha,
                "version_tag": "v1.2.3",
                "image_tag": tampered.image_tag().unwrap(),
                "artifact_digest": expected_digest,
            }),
        )
        .expect("parse tampered");
        assert_eq!(tampered_status.status, ProviderReportedStatus::Failed);
        assert_eq!(
            tampered_status.error.as_deref(),
            Some("artifact_digest_mismatch")
        );
    }

    fn candidate_lane_request(lane: &str, artifact_digest: &str) -> ProviderDeploymentRequest {
        let config = json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/orchid",
            "workflow": "deploy.yml",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/gitea-token"
        });
        candidate_lane_request_with_config(lane, artifact_digest, config)
    }

    fn candidate_lane_request_with_config(
        lane: &str,
        artifact_digest: &str,
        config: Value,
    ) -> ProviderDeploymentRequest {
        let mut req = request(config, Some("v1.2.3"));
        let (kind, source_type, source_ref) = match lane {
            "beta" => (
                EnvironmentKind::Beta,
                DeploymentSourceType::Candidate,
                "candidate:test",
            ),
            "production" => (
                EnvironmentKind::Production,
                DeploymentSourceType::Tag,
                "beta:test",
            ),
            "rollback" => (
                EnvironmentKind::Production,
                DeploymentSourceType::Tag,
                "rollback:test",
            ),
            other => panic!("unknown lane {other}"),
        };
        req.environment_kind = kind;
        req.source_type = source_type;
        req.source_ref = Some(source_ref.to_owned());
        req.candidate_facts = Some(ProviderCandidateFacts {
            verified: true,
            selection_contiguous: true,
            head_commit: Some(req.commit_sha.clone()),
            tree_sha: Some("e".repeat(40)),
            artifact_digest: Some(artifact_digest.to_owned()),
            source_commits: vec!["b".repeat(40)],
        });
        req
    }

    #[tokio::test]
    async fn candidate_artifact_digest_missing_or_mismatched_fails_beta_production_and_rollback() {
        let expected_digest = format!("sha256:{}", "d".repeat(64));
        let other_digest = format!("sha256:{}", "f".repeat(64));
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )]));
        for lane in ["beta", "production", "rollback"] {
            let req = candidate_lane_request(lane, &expected_digest);
            let image = req.image_tag().expect("image tag");
            let status_payload = |digest: Option<&str>| {
                let mut body = json!({
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": req.commit_sha,
                    "version_tag": "v1.2.3",
                    "image_tag": image,
                    "html_url": "https://gitea.example.invalid/atrium/orchid/actions/runs/7"
                });
                if let Some(value) = digest {
                    body["artifact_digest"] = json!(value);
                }
                body
            };
            let confirmed =
                GiteaActionsProvider::parse_status(&req, &status_payload(Some(&expected_digest)))
                    .expect("matching status");
            assert_eq!(
                confirmed.status,
                ProviderReportedStatus::Succeeded,
                "{lane}"
            );
            assert_eq!(
                confirmed.artifact_digest.as_deref(),
                Some(expected_digest.as_str()),
                "{lane}"
            );
            let missing = GiteaActionsProvider::parse_status(&req, &status_payload(None))
                .expect("missing digest status");
            assert_eq!(missing.status, ProviderReportedStatus::Failed, "{lane}");
            assert_eq!(
                missing.error.as_deref(),
                Some("missing_artifact_digest_confirmation"),
                "{lane}"
            );
            let mismatched =
                GiteaActionsProvider::parse_status(&req, &status_payload(Some(&other_digest)))
                    .expect("mismatched digest status");
            assert_eq!(mismatched.status, ProviderReportedStatus::Failed, "{lane}");
            assert_eq!(
                mismatched.error.as_deref(),
                Some("artifact_digest_mismatch"),
                "{lane}"
            );
            assert_ne!(
                mismatched.commit_sha.as_deref(),
                None,
                "the lane keeps the reported commit identity but never succeeds"
            );
            for (primary, secondary) in [
                (expected_digest.as_str(), other_digest.as_str()),
                (other_digest.as_str(), expected_digest.as_str()),
            ] {
                let mut conflicting = status_payload(Some(primary));
                conflicting["bundle_digest"] = json!(secondary);
                assert_eq!(
                    GiteaActionsProvider::parse_status(&req, &conflicting).err(),
                    Some(ProviderError::Rejected(
                        "conflicting_identity_aliases".to_owned()
                    )),
                    "{lane}: conflicting artifact digest aliases must never succeed"
                );
            }
            let mut alias_only = status_payload(None);
            alias_only["bundle_digest"] = json!(expected_digest);
            let alias_confirmed = GiteaActionsProvider::parse_status(&req, &alias_only)
                .expect("alias-only matching digest status");
            assert_eq!(
                alias_confirmed.status,
                ProviderReportedStatus::Succeeded,
                "{lane}"
            );
            assert_eq!(
                alias_confirmed.artifact_digest.as_deref(),
                Some(expected_digest.as_str()),
                "{lane}"
            );

            // Exercise the operational Gitea polling path with an isolated recording transport.
            let transport = Arc::new(RecordingTransport::new(vec![
                response(json!({"id": 7})),
                response(json!({
                    "workflow_runs": [{
                        "id": 7,
                        "status": "completed",
                        "conclusion": "success",
                        "head_sha": req.commit_sha,
                        "version_tag": "v1.2.3",
                        "image_tag": image,
                    }]
                })),
                response(json!({
                    "workflow_runs": [{
                        "id": 7,
                        "status": "completed",
                        "conclusion": "success",
                        "head_sha": req.commit_sha,
                        "version_tag": "v1.2.3",
                        "image_tag": image,
                        "artifact_digest": other_digest,
                    }]
                })),
                response(json!({
                    "workflow_runs": [{
                        "id": 7,
                        "status": "completed",
                        "conclusion": "success",
                        "head_sha": req.commit_sha,
                        "version_tag": "v1.2.3",
                        "image_tag": image,
                        "artifact_digest": expected_digest,
                        "bundle_digest": other_digest,
                    }]
                })),
                response(json!({
                    "workflow_runs": [{
                        "id": 7,
                        "status": "completed",
                        "conclusion": "success",
                        "head_sha": req.commit_sha,
                        "version_tag": "v1.2.3",
                        "image_tag": image,
                        "artifact_digest": other_digest,
                        "bundle_digest": expected_digest,
                    }]
                })),
                response(json!({
                    "workflow_runs": [{
                        "id": 7,
                        "status": "completed",
                        "conclusion": "success",
                        "head_sha": req.commit_sha,
                        "version_tag": "v1.2.3",
                        "image_tag": image,
                        "artifact_digest": expected_digest,
                    }]
                })),
            ]));
            let gitea = GiteaActionsProvider::new(Some(transport), Some(resolver.clone()));
            let dispatch = gitea.trigger(&req).await.expect("dispatch");
            let polled_missing = gitea
                .poll(&req, &dispatch.handle)
                .await
                .expect("poll missing");
            assert_eq!(
                polled_missing.status,
                ProviderReportedStatus::Failed,
                "{lane}"
            );
            assert_eq!(
                polled_missing.error.as_deref(),
                Some("missing_artifact_digest_confirmation"),
                "{lane}"
            );
            let polled_mismatch = gitea
                .poll(&req, &dispatch.handle)
                .await
                .expect("poll mismatch");
            assert_eq!(
                polled_mismatch.status,
                ProviderReportedStatus::Failed,
                "{lane}"
            );
            assert_eq!(
                polled_mismatch.error.as_deref(),
                Some("artifact_digest_mismatch"),
                "{lane}"
            );
            for _ in 0..2 {
                assert_eq!(
                    gitea.poll(&req, &dispatch.handle).await.err(),
                    Some(ProviderError::Rejected(
                        "conflicting_identity_aliases".to_owned()
                    )),
                    "{lane}: conflicting artifact digest aliases in Gitea poll must fail"
                );
            }
            let polled_success = gitea
                .poll(&req, &dispatch.handle)
                .await
                .expect("poll success");
            assert_eq!(
                polled_success.status,
                ProviderReportedStatus::Succeeded,
                "{lane}"
            );
        }

        // The generic webhook adapter shares the same server-verified candidate facts and status
        // confirmation contract, so missing/mismatched digests also fail closed for every lane.
        let webhook_resolver: Arc<dyn ProviderSecretResolver> =
            Arc::new(MapSecretResolver::new([(
                "secret://atrium/webhook-hmac".to_owned(),
                "TEST_WEBHOOK_SECRET".to_owned(),
            )]));
        for lane in ["beta", "production", "rollback"] {
            let config = json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "image_repository": "registry.example.invalid/atrium/orchid",
                "secret_ref": "secret://atrium/webhook-hmac"
            });
            let req = candidate_lane_request_with_config(lane, &expected_digest, config);
            let image = req.image_tag().expect("image tag");
            let status_payload = |digest: Option<&str>| {
                let mut body = json!({
                    "run_id": "run-1",
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": req.commit_sha,
                    "version_tag": "v1.2.3",
                    "image_tag": image,
                    "html_url": "https://ci.example.invalid/runs/run-1"
                });
                if let Some(value) = digest {
                    body["artifact_digest"] = json!(value);
                }
                body
            };
            let mut webhook_conflict_a = status_payload(Some(&expected_digest));
            webhook_conflict_a["bundle_digest"] = json!(&other_digest);
            let mut webhook_conflict_b = status_payload(Some(&other_digest));
            webhook_conflict_b["bundle_digest"] = json!(&expected_digest);
            let transport = Arc::new(RecordingTransport::new(vec![
                response(json!({"run_id": "run-1"})),
                response(status_payload(None)),
                response(status_payload(Some(&other_digest))),
                response(webhook_conflict_a),
                response(webhook_conflict_b),
                response(status_payload(Some(&expected_digest))),
            ]));
            let webhook =
                GenericWebhookProvider::new(Some(transport), Some(webhook_resolver.clone()));
            let dispatch = webhook.trigger(&req).await.expect("webhook dispatch");
            assert_eq!(dispatch.handle["run_id"], "run-1");
            let polled_missing = webhook
                .poll(&req, &dispatch.handle)
                .await
                .expect("webhook poll missing");
            assert_eq!(
                polled_missing.status,
                ProviderReportedStatus::Failed,
                "{lane}"
            );
            assert_eq!(
                polled_missing.error.as_deref(),
                Some("missing_artifact_digest_confirmation"),
                "{lane}"
            );
            let polled_mismatch = webhook
                .poll(&req, &dispatch.handle)
                .await
                .expect("webhook poll mismatch");
            assert_eq!(
                polled_mismatch.status,
                ProviderReportedStatus::Failed,
                "{lane}"
            );
            assert_eq!(
                polled_mismatch.error.as_deref(),
                Some("artifact_digest_mismatch"),
                "{lane}"
            );
            for _ in 0..2 {
                assert_eq!(
                    webhook.poll(&req, &dispatch.handle).await.err(),
                    Some(ProviderError::Rejected(
                        "conflicting_identity_aliases".to_owned()
                    )),
                    "{lane}: conflicting artifact digest aliases in webhook poll must fail"
                );
            }
            let polled_success = webhook
                .poll(&req, &dispatch.handle)
                .await
                .expect("webhook poll success");
            assert_eq!(
                polled_success.status,
                ProviderReportedStatus::Succeeded,
                "{lane}"
            );
        }
    }

    #[tokio::test]
    async fn candidate_artifact_digest_missing_mismatched_malformed_or_conflicting_never_confirms_any_lane()
     {
        let expected_digest = format!("sha256:{}", "d".repeat(64));
        let other_digest = format!("sha256:{}", "f".repeat(64));
        let malformed_digest = "sha256:not-a-valid-digest".to_owned();
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([
            (
                "secret://atrium/gitea-token".to_owned(),
                "TEST_GITEA_SECRET_VALUE".to_owned(),
            ),
            (
                "secret://atrium/webhook-hmac".to_owned(),
                "TEST_WEBHOOK_SECRET".to_owned(),
            ),
        ]));
        let gitea_config = json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/orchid",
            "workflow": "deploy.yml",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/gitea-token"
        });
        let webhook_config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://ci.example.invalid/hooks/deploy",
            "status_url": "https://ci.example.invalid/status/1",
            "image_repository": "registry.example.invalid/atrium/orchid",
            "secret_ref": "secret://atrium/webhook-hmac"
        });
        for lane in ["beta", "production", "rollback"] {
            // Missing, empty, malformed or non-immutable candidate digests are rejected before
            // any trigger/rollback dispatch reaches an isolated transport.
            for bad_digest in [
                None,
                Some(String::new()),
                Some("sha256:short".to_owned()),
                Some(malformed_digest.clone()),
            ] {
                let mut gitea_req = candidate_lane_request_with_config(
                    lane,
                    &expected_digest,
                    gitea_config.clone(),
                );
                gitea_req
                    .candidate_facts
                    .as_mut()
                    .expect("candidate facts")
                    .artifact_digest = bad_digest.clone();
                let gitea_transport = Arc::new(RecordingTransport::new(vec![]));
                let gitea = GiteaActionsProvider::new(
                    Some(gitea_transport.clone()),
                    Some(resolver.clone()),
                );
                assert_eq!(
                    validate_provider_request(&gitea_req).err(),
                    Some(ProviderError::Rejected(
                        "candidate_identity_missing".to_owned()
                    )),
                    "{lane} gitea invalid digest {bad_digest:?}"
                );
                assert_eq!(
                    gitea.trigger(&gitea_req).await.err(),
                    Some(ProviderError::Rejected(
                        "candidate_identity_missing".to_owned()
                    )),
                    "{lane} gitea trigger invalid digest {bad_digest:?}"
                );
                assert_eq!(
                    gitea.rollback(&gitea_req, &json!({})).await.err(),
                    Some(ProviderError::Rejected(
                        "candidate_identity_missing".to_owned()
                    )),
                    "{lane} gitea rollback invalid digest {bad_digest:?}"
                );
                assert_eq!(
                    gitea_transport.requests().len(),
                    0,
                    "{lane} gitea invalid digest must not dispatch"
                );

                let mut webhook_req = candidate_lane_request_with_config(
                    lane,
                    &expected_digest,
                    webhook_config.clone(),
                );
                webhook_req
                    .candidate_facts
                    .as_mut()
                    .expect("candidate facts")
                    .artifact_digest = bad_digest.clone();
                let webhook_transport = Arc::new(RecordingTransport::new(vec![]));
                let webhook = GenericWebhookProvider::new(
                    Some(webhook_transport.clone()),
                    Some(resolver.clone()),
                );
                assert_eq!(
                    webhook.trigger(&webhook_req).await.err(),
                    Some(ProviderError::Rejected(
                        "candidate_identity_missing".to_owned()
                    )),
                    "{lane} webhook trigger invalid digest {bad_digest:?}"
                );
                assert_eq!(
                    webhook.rollback(&webhook_req, &json!({})).await.err(),
                    Some(ProviderError::Rejected(
                        "candidate_identity_missing".to_owned()
                    )),
                    "{lane} webhook rollback invalid digest {bad_digest:?}"
                );
                assert_eq!(
                    webhook_transport.requests().len(),
                    0,
                    "{lane} webhook invalid digest must not dispatch"
                );
            }

            // Provider status confirmations without a matching immutable digest never confirm
            // success for beta, production or rollback, regardless of malformed/conflicting data.
            let gitea_req =
                candidate_lane_request_with_config(lane, &expected_digest, gitea_config.clone());
            let image = gitea_req.image_tag().expect("image tag");
            let gitea_status = |digest: Option<&str>| {
                let mut body = json!({
                    "id": 7,
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": gitea_req.commit_sha,
                    "version_tag": "v1.2.3",
                    "image_tag": image,
                    "html_url": "https://gitea.example.invalid/atrium/orchid/actions/runs/7"
                });
                if let Some(digest) = digest {
                    body["artifact_digest"] = json!(digest);
                }
                body
            };
            let mut gitea_empty_alias = gitea_status(None);
            gitea_empty_alias["artifact_digest"] = json!("");
            let mut gitea_conflict_a = gitea_status(Some(&expected_digest));
            gitea_conflict_a["bundle_digest"] = json!(&other_digest);
            let mut gitea_conflict_b = gitea_status(Some(&other_digest));
            gitea_conflict_b["bundle_digest"] = json!(&expected_digest);
            let gitea_transport = Arc::new(RecordingTransport::new(vec![
                response(json!({"id": 7})),
                response(gitea_status(None)),
                response(gitea_status(Some(&malformed_digest))),
                response(gitea_status(Some(&other_digest))),
                response(gitea_empty_alias),
                response(gitea_conflict_a),
                response(gitea_conflict_b),
            ]));
            let gitea = GiteaActionsProvider::new(Some(gitea_transport), Some(resolver.clone()));
            let gitea_dispatch = gitea.trigger(&gitea_req).await.expect("gitea dispatch");
            for (label, expected_error) in [
                ("missing", "missing_artifact_digest_confirmation"),
                ("malformed", "artifact_digest_mismatch"),
                ("mismatched", "artifact_digest_mismatch"),
            ] {
                let report = gitea
                    .poll(&gitea_req, &gitea_dispatch.handle)
                    .await
                    .expect("gitea status report");
                assert_eq!(
                    report.status,
                    ProviderReportedStatus::Failed,
                    "{lane} gitea {label} digest must never succeed"
                );
                assert_eq!(
                    report.error.as_deref(),
                    Some(expected_error),
                    "{lane} gitea {label} digest error"
                );
            }
            assert_eq!(
                gitea.poll(&gitea_req, &gitea_dispatch.handle).await.err(),
                Some(ProviderError::Rejected("invalid_identity_alias".to_owned())),
                "{lane} gitea empty digest alias must fail closed"
            );
            for conflict_index in 0..2 {
                assert_eq!(
                    gitea.poll(&gitea_req, &gitea_dispatch.handle).await.err(),
                    Some(ProviderError::Rejected(
                        "conflicting_identity_aliases".to_owned()
                    )),
                    "{lane} gitea conflicting digest alias #{conflict_index} must fail closed"
                );
            }

            let webhook_req =
                candidate_lane_request_with_config(lane, &expected_digest, webhook_config.clone());
            let webhook_image = webhook_req.image_tag().expect("webhook image tag");
            let webhook_status = |digest: Option<&str>| {
                let mut body = json!({
                    "run_id": "run-1",
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": webhook_req.commit_sha,
                    "version_tag": "v1.2.3",
                    "image_tag": webhook_image,
                    "html_url": "https://ci.example.invalid/runs/run-1"
                });
                if let Some(digest) = digest {
                    body["artifact_digest"] = json!(digest);
                }
                body
            };
            let mut webhook_conflict_a = webhook_status(Some(&expected_digest));
            webhook_conflict_a["bundle_digest"] = json!(&other_digest);
            let webhook_transport = Arc::new(RecordingTransport::new(vec![
                response(json!({"run_id": "run-1"})),
                response(webhook_status(None)),
                response(webhook_status(Some(&malformed_digest))),
                response(webhook_status(Some(&other_digest))),
                response(webhook_conflict_a),
            ]));
            let webhook =
                GenericWebhookProvider::new(Some(webhook_transport), Some(resolver.clone()));
            let webhook_dispatch = webhook
                .trigger(&webhook_req)
                .await
                .expect("webhook dispatch");
            for (label, expected_error) in [
                ("missing", "missing_artifact_digest_confirmation"),
                ("malformed", "artifact_digest_mismatch"),
                ("mismatched", "artifact_digest_mismatch"),
            ] {
                let report = webhook
                    .poll(&webhook_req, &webhook_dispatch.handle)
                    .await
                    .expect("webhook status report");
                assert_eq!(
                    report.status,
                    ProviderReportedStatus::Failed,
                    "{lane} webhook {label} digest must never succeed"
                );
                assert_eq!(
                    report.error.as_deref(),
                    Some(expected_error),
                    "{lane} webhook {label} digest error"
                );
            }
            assert_eq!(
                webhook
                    .poll(&webhook_req, &webhook_dispatch.handle)
                    .await
                    .err(),
                Some(ProviderError::Rejected(
                    "conflicting_identity_aliases".to_owned()
                )),
                "{lane} webhook conflicting digest alias must fail closed"
            );
        }
    }

    #[test]
    fn candidate_composition_nested_and_outer_reports_fail_closed() {
        let config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://ci.example.invalid/hooks/compose",
            "status_url": "https://ci.example.invalid/status/compose",
            "secret_ref": "env://ATRIUM_SECRET_WEBHOOK_COMPOSE"
        });
        let mut request = composition_request(config);
        request.composition = CandidateCompositionRequest {
            project_id: request.composition.project_id.clone(),
            environment_id: request.composition.environment_id.clone(),
            name: "Nested candidate".to_owned(),
            base_commit: "1".repeat(40),
            tasks: vec![atrium_core::environments::CandidateCompositionTask {
                task_id: Uuid::now_v7().to_string(),
                base_commit: "1".repeat(40),
                head_commit: "2".repeat(40),
                merge_commit: "3".repeat(40),
            }],
        };
        request.request_digest =
            atrium_core::environments::candidate_composition_request_digest(&request.composition);
        let composed = "d".repeat(40);
        let tree = "e".repeat(40);
        let artifact = format!("sha256:{}", "f".repeat(64));
        let inner = json!({
            "status": "succeeded",
            "composed_commit_sha": composed,
            "tree_sha": tree,
            "artifact_digest": artifact,
            "source_commits": ["2".repeat(40)],
            "base_commit": "1".repeat(40),
            "verified_ancestors": ["1".repeat(40), "2".repeat(40)],
            "tests_passed": true,
            "test_summary": "nested tests passed"
        });

        // Agreeing outer/nested success evidence remains valid.
        let agreeing = json!({
            "status": "succeeded",
            "tests_passed": true,
            "composition": inner.clone()
        });
        let report = parse_candidate_composition_body(&agreeing, &request)
            .expect("agreeing parse")
            .expect("agreeing report");
        assert_eq!(report.status, CandidateCompositionStatus::Succeeded);
        assert_eq!(
            report.composed_commit_sha.as_deref(),
            Some(composed.as_str())
        );
        assert_eq!(report.artifact_digest.as_deref(), Some(artifact.as_str()));

        let assert_not_success =
            |label: &str, body: Value, expected: CandidateCompositionStatus| {
                let report = parse_candidate_composition_body(&body, &request)
                    .expect("parse")
                    .expect("report");
                assert_eq!(report.status, expected, "{label}");
                assert_ne!(
                    report.status,
                    CandidateCompositionStatus::Succeeded,
                    "{label} must never succeed"
                );
                assert!(
                    atrium_core::environments::validate_candidate_composition_report(
                        &request.composition,
                        &report,
                    )
                    .is_err(),
                    "{label} must fail core validation"
                );
            };

        // Outer envelope contradictions dominate a success-looking nested report.
        assert_not_success(
            "outer tests_passed false",
            json!({"status": "succeeded", "tests_passed": false, "composition": inner.clone()}),
            CandidateCompositionStatus::TestsFailed,
        );
        assert_not_success(
            "outer conflicts",
            json!({"status": "succeeded", "conflicts": ["src/lib.rs"], "composition": inner.clone()}),
            CandidateCompositionStatus::Conflict,
        );
        assert_not_success(
            "outer error without status",
            json!({"error": "outer workflow failure", "composition": inner.clone()}),
            CandidateCompositionStatus::Failed,
        );
        assert_not_success(
            "outer success false",
            json!({"success": false, "composition": inner.clone()}),
            CandidateCompositionStatus::Failed,
        );
        assert_not_success(
            "outer artifact digest mismatch",
            json!({
                "status": "succeeded",
                "tests_passed": true,
                "artifact_digest": format!("sha256:{}", "9".repeat(64)),
                "composition": inner.clone()
            }),
            CandidateCompositionStatus::Failed,
        );
        assert_not_success(
            "outer composed commit mismatch",
            json!({
                "status": "succeeded",
                "tests_passed": true,
                "composed_commit_sha": "9".repeat(40),
                "composition": inner.clone()
            }),
            CandidateCompositionStatus::Failed,
        );
        assert_not_success(
            "outer source commits mismatch",
            json!({
                "status": "succeeded",
                "tests_passed": true,
                "source_commits": ["9".repeat(40)],
                "composition": inner.clone()
            }),
            CandidateCompositionStatus::Failed,
        );
        assert_not_success(
            "outer base commit mismatch",
            json!({
                "status": "succeeded",
                "tests_passed": true,
                "base_commit": "9".repeat(40),
                "composition": inner.clone()
            }),
            CandidateCompositionStatus::Failed,
        );
        assert_not_success(
            "outer verified ancestors mismatch",
            json!({
                "status": "succeeded",
                "tests_passed": true,
                "verified_ancestors": ["1".repeat(40), "9".repeat(40)],
                "composition": inner.clone()
            }),
            CandidateCompositionStatus::Failed,
        );
        assert_not_success(
            "non-object nested composition",
            json!({"status": "succeeded", "tests_passed": true, "composition": "success"}),
            CandidateCompositionStatus::Failed,
        );

        // Inner test failure cannot be rescued by an outer passing flag.
        let mut inner_failed_tests = inner.clone();
        inner_failed_tests["tests_passed"] = Value::Bool(false);
        assert_not_success(
            "inner tests false outer true",
            json!({"status": "succeeded", "tests_passed": true, "composition": inner_failed_tests}),
            CandidateCompositionStatus::TestsFailed,
        );

        // Adapter path: a webhook synchronous nested report with a conflicting outer digest is
        // rejected rather than frozen as success.
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([(
            "env://ATRIUM_SECRET_WEBHOOK_COMPOSE".to_owned(),
            "TEST_WEBHOOK_COMPOSE_SECRET".to_owned(),
        )]));
        let transport = Arc::new(RecordingTransport::new(vec![response(json!({
            "status": "succeeded",
            "tests_passed": true,
            "artifact_digest": format!("sha256:{}", "9".repeat(64)),
            "composition": inner
        }))]));
        let webhook = GenericWebhookProvider::new(Some(transport), Some(resolver));
        let report = tokio::runtime::Runtime::new()
            .expect("runtime")
            .block_on(webhook.compose_candidate(&request))
            .expect("webhook compose");
        assert_eq!(report.status, CandidateCompositionStatus::Failed);
        assert!(
            atrium_core::environments::validate_candidate_composition_report(
                &request.composition,
                &report,
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn generic_webhook_requires_status_url_confirmation_path() {
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([(
            "secret://atrium/webhook-hmac".to_owned(),
            "TEST_WEBHOOK_SECRET".to_owned(),
        )]));
        let missing_status_config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://ci.example.invalid/hooks/deploy",
            "secret_ref": "secret://atrium/webhook-hmac"
        });
        assert_eq!(
            validate_provider_config_shape(&missing_status_config).err(),
            Some(ProviderError::InvalidConfig("status_url"))
        );
        assert_eq!(
            provider_secret_binding_requirements(&missing_status_config).err(),
            Some(ProviderError::InvalidConfig("status_url"))
        );
        let complete_config = json!({
            "provider": "generic_webhook",
            "webhook_url": "https://ci.example.invalid/hooks/deploy",
            "status_url": "https://ci.example.invalid/status/1",
            "cancel_url": "https://ci.example.invalid/hooks/cancel",
            "secret_ref": "secret://atrium/webhook-hmac"
        });
        assert!(validate_provider_config_shape(&complete_config).is_ok());
        let requirements = provider_secret_binding_requirements(&complete_config)
            .expect("complete webhook requirements");
        assert_eq!(requirements.len(), 3);
        assert!(
            requirements
                .iter()
                .any(|requirement| requirement.destination == "https://ci.example.invalid/status/1")
        );

        let missing_transport = Arc::new(RecordingTransport::new(vec![response(
            json!({"run_id": "run-1"}),
        )]));
        let missing_provider =
            GenericWebhookProvider::new(Some(missing_transport.clone()), Some(resolver.clone()));
        let missing_request = request(missing_status_config, Some("v1"));
        assert_eq!(
            missing_provider.trigger(&missing_request).await.err(),
            Some(ProviderError::InvalidConfig("status_url"))
        );
        assert_eq!(
            missing_transport.requests().len(),
            0,
            "unconfirmable webhook must not be dispatched"
        );

        let transport = Arc::new(RecordingTransport::new(vec![response(
            json!({"run_id": "run-1"}),
        )]));
        let provider = GenericWebhookProvider::new(Some(transport.clone()), Some(resolver));
        let complete_request = request(complete_config, Some("v1"));
        let dispatch = provider
            .trigger(&complete_request)
            .await
            .expect("confirmed webhook dispatch");
        assert_eq!(
            dispatch.handle["status_url"],
            "https://ci.example.invalid/status/1"
        );
        assert_eq!(transport.requests().len(), 1);
        let mut missing_handle = dispatch.handle.clone();
        missing_handle["status_url"] = Value::Null;
        assert_eq!(
            provider
                .poll(&complete_request, &missing_handle)
                .await
                .err(),
            Some(ProviderError::Rejected(
                "dispatch_handle_mismatch".to_owned()
            ))
        );
        assert_eq!(
            transport.requests().len(),
            1,
            "poll without a confirmation URL must not call the transport"
        );
    }

    #[tokio::test]
    async fn gitea_polling_uses_run_specific_endpoint_independent_of_latest_window() {
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )]));
        let req = request(
            json!({
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "workflow": "deploy.yml",
                "image_repository": "registry.example.invalid/atrium/orchid",
                "secret_ref": "secret://atrium/gitea-token"
            }),
            Some("v1.2.3"),
        );
        let image = req.image_tag().expect("image");
        // Simulate the dispatched run having fallen out of every "latest runs" window: only the
        // run-specific endpoint can confirm it.
        let transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"id": 4200})),
            response(json!({
                "id": 4200,
                "status": "completed",
                "conclusion": "success",
                "head_sha": req.commit_sha,
                "version_tag": "v1.2.3",
                "image_tag": image,
                "html_url": "https://gitea.example.invalid/atrium/orchid/actions/runs/4200"
            })),
        ]));
        let provider = GiteaActionsProvider::new(Some(transport.clone()), Some(resolver.clone()));
        let dispatch = provider.trigger(&req).await.expect("trigger");
        assert_eq!(
            dispatch.handle["status_url"],
            "https://gitea.example.invalid/api/v1/repos/atrium/orchid/actions/runs/4200"
        );
        assert!(
            !dispatch.handle["status_url"]
                .as_str()
                .unwrap_or_default()
                .contains("limit=")
        );
        let report = provider.poll(&req, &dispatch.handle).await.expect("poll");
        assert_eq!(report.status, ProviderReportedStatus::Succeeded);
        assert_eq!(report.commit_sha.as_deref(), Some(req.commit_sha.as_str()));
        let requests = transport.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(
            requests[1].url,
            "https://gitea.example.invalid/api/v1/repos/atrium/orchid/actions/runs/4200"
        );
        assert!(!requests[1].url.contains("limit="));
        assert!(!requests[1].url.contains("/workflows/"));

        // Candidate composition polling also targets the exact run endpoint instead of a
        // workflow run-list window.
        let compose_request = composition_request(json!({
            "provider": "gitea_actions",
            "base_url": "https://gitea.example.invalid",
            "repository": "atrium/orchid",
            "workflow": "deploy.yml",
            "candidate_workflow": "candidate.yml",
            "secret_ref": "secret://atrium/gitea-token"
        }));
        let compose_transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"id": 7700})),
            response(json!({
                "id": 7700,
                "status": "completed",
                "conclusion": "success",
                "composed_commit_sha": "a".repeat(40),
                "tree_sha": "b".repeat(40),
                "artifact_digest": format!("sha256:{}", "c".repeat(64)),
                "source_commits": ["2".repeat(40)],
                "base_commit": "1".repeat(40),
                "verified_ancestors": ["1".repeat(40), "2".repeat(40)],
                "tests_passed": true,
                "test_summary": "run-specific compose tests passed"
            })),
        ]));
        let compose_provider =
            GiteaActionsProvider::new(Some(compose_transport.clone()), Some(resolver));
        let report = compose_provider
            .compose_candidate(&compose_request)
            .await
            .expect("compose polled");
        assert_eq!(
            report.status,
            CandidateCompositionStatus::Succeeded,
            "{:?}",
            report.error
        );
        let compose_requests = compose_transport.requests();
        assert_eq!(compose_requests.len(), 2);
        assert_eq!(
            compose_requests[1].url,
            "https://gitea.example.invalid/api/v1/repos/atrium/orchid/actions/runs/7700"
        );
        assert!(!compose_requests[1].url.contains("limit="));
    }

    #[tokio::test]
    async fn conflicting_deployment_identity_aliases_fail_closed_across_status_and_poll() {
        let expected_digest = format!("sha256:{}", "d".repeat(64));
        let req = candidate_lane_request("beta", &expected_digest);
        let image = req.image_tag().expect("image");
        let base_status = || {
            json!({
                "id": 7,
                "run_id": "7",
                "status": "completed",
                "conclusion": "success",
                "head_sha": req.commit_sha,
                "commit_sha": req.commit_sha,
                "version_tag": "v1.2.3",
                "tag": "v1.2.3",
                "image_tag": image,
                "artifact_digest": expected_digest,
                "bundle_digest": expected_digest,
                "html_url": "https://gitea.example.invalid/atrium/orchid/actions/runs/7"
            })
        };
        let consistent =
            GiteaActionsProvider::parse_status(&req, &base_status()).expect("consistent aliases");
        assert_eq!(consistent.status, ProviderReportedStatus::Succeeded);
        assert_eq!(consistent.run_id.as_deref(), Some("7"));

        let mut commit_conflict = base_status();
        commit_conflict["commit_sha"] = json!("f".repeat(40));
        assert_eq!(
            GiteaActionsProvider::parse_status(&req, &commit_conflict).err(),
            Some(ProviderError::Rejected(
                "conflicting_identity_aliases".to_owned()
            ))
        );
        let mut tag_conflict = base_status();
        tag_conflict["tag"] = json!("v9.9.9");
        assert_eq!(
            GiteaActionsProvider::parse_status(&req, &tag_conflict).err(),
            Some(ProviderError::Rejected(
                "conflicting_identity_aliases".to_owned()
            ))
        );
        let mut malformed_digest = base_status();
        malformed_digest["artifact_digest"] = json!(123);
        assert_eq!(
            GiteaActionsProvider::parse_status(&req, &malformed_digest).err(),
            Some(ProviderError::Rejected("invalid_identity_alias".to_owned()))
        );
        let mut run_id_conflict = base_status();
        run_id_conflict["run_id"] = json!("8");
        assert_eq!(
            GiteaActionsProvider::parse_status(&req, &run_id_conflict).err(),
            Some(ProviderError::Rejected(
                "conflicting_run_correlation".to_owned()
            ))
        );

        // Polling fails closed when the selected run carries conflicting run-id or commit-alias
        // identity instead of silently picking the first alias.
        let resolver: Arc<dyn ProviderSecretResolver> = Arc::new(MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )]));
        let transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"id": 7})),
            response(json!({
                "workflow_runs": [{
                    "id": 7,
                    "run_id": "8",
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": req.commit_sha,
                    "version_tag": "v1.2.3",
                    "tag": "v1.2.3",
                    "image_tag": image,
                    "artifact_digest": expected_digest,
                    "bundle_digest": expected_digest
                }]
            })),
            response(json!({
                "workflow_runs": [{
                    "id": 7,
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": req.commit_sha,
                    "commit_sha": "f".repeat(40),
                    "version_tag": "v1.2.3",
                    "tag": "v1.2.3",
                    "image_tag": image,
                    "artifact_digest": expected_digest,
                    "bundle_digest": expected_digest
                }]
            })),
        ]));
        let provider = GiteaActionsProvider::new(Some(transport.clone()), Some(resolver));
        let dispatch = provider.trigger(&req).await.expect("dispatch");
        assert_eq!(
            provider.poll(&req, &dispatch.handle).await.err(),
            Some(ProviderError::Rejected(
                "conflicting_run_correlation".to_owned()
            ))
        );
        assert_eq!(
            provider.poll(&req, &dispatch.handle).await.err(),
            Some(ProviderError::Rejected(
                "conflicting_identity_aliases".to_owned()
            ))
        );
        assert_eq!(transport.requests().len(), 3);
    }

    #[test]
    fn outbound_transport_request_validation_rejects_unsafe_urls_and_headers() {
        let mut headers = BTreeMap::new();
        headers.insert("Authorization".to_owned(), "token TEST".to_owned());
        let valid = HttpRequestTemplate {
            method: "POST",
            url: "https://gitea.example.invalid/api/v1/repos/atrium/orchid/dispatches".to_owned(),
            headers: headers.clone(),
            body: json!({"ref": "dev"}),
        };
        assert!(validate_outbound_request(&valid).is_ok());

        for unsafe_url in [
            "https://user:secret@gitea.example.invalid/api",
            "https://gitea.example.invalid/api?token=leaked",
            " https://gitea.example.invalid/api",
            "file:///etc/passwd",
            "https://gitea.example.invalid/api#fragment",
        ] {
            let mut request = valid.clone();
            request.url = unsafe_url.to_owned();
            assert_eq!(
                validate_outbound_request(&request).err(),
                Some(ProviderError::InvalidConfig("request_url")),
                "{unsafe_url}"
            );
        }
        let mut bad_value = valid.clone();
        bad_value
            .headers
            .insert("Authorization".to_owned(), "token x\r\ny".to_owned());
        assert_eq!(
            validate_outbound_request(&bad_value).err(),
            Some(ProviderError::InvalidConfig("request_headers"))
        );
        let mut bad_name = valid.clone();
        bad_name
            .headers
            .insert("Bad: Name".to_owned(), "value".to_owned());
        assert_eq!(
            validate_outbound_request(&bad_name).err(),
            Some(ProviderError::InvalidConfig("request_headers"))
        );
        let mut bad_method = valid;
        bad_method.method = "TRACE";
        assert_eq!(
            validate_outbound_request(&bad_method).err(),
            Some(ProviderError::InvalidConfig("http_method"))
        );
    }

    #[test]
    fn status_observation_failure_classification_separates_transient_outages_from_terminal_errors()
    {
        for transient in [
            ProviderError::Unavailable,
            ProviderError::Rejected("http_status_408".to_owned()),
            ProviderError::Rejected("http_status_429".to_owned()),
            ProviderError::Rejected("http_status_500".to_owned()),
            ProviderError::Rejected("http_status_503".to_owned()),
            ProviderError::Rejected("http_status_599".to_owned()),
        ] {
            assert!(
                transient.is_transient_observation_failure(),
                "{transient:?} must be a transient observation failure"
            );
        }
        assert_eq!(
            ProviderError::Unavailable.transient_observation_code(),
            "provider_unavailable"
        );
        assert_eq!(
            ProviderError::Rejected("http_status_503".to_owned()).transient_observation_code(),
            "http_status_503"
        );
        for terminal in [
            ProviderError::Rejected("http_status_400".to_owned()),
            ProviderError::Rejected("http_status_404".to_owned()),
            ProviderError::Rejected("dispatch_handle_mismatch".to_owned()),
            ProviderError::Rejected("commit_confirmation_mismatch".to_owned()),
            ProviderError::InvalidConfig("status_url"),
        ] {
            assert!(
                !terminal.is_transient_observation_failure(),
                "{terminal:?} must not be classified as a transient outage"
            );
        }
    }

    #[tokio::test]
    async fn non_success_http_status_poll_responses_are_transient_observation_failures() {
        let gitea_resolver = Arc::new(MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )]));
        let gitea_req = request(
            json!({
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "workflow": "deploy.yml",
                "image_repository": "registry.example.invalid/atrium/orchid",
                "secret_ref": "secret://atrium/gitea-token"
            }),
            Some("v1.2.3"),
        );
        let gitea_transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"id": 42})),
            ProviderHttpResponse {
                status: 503,
                body: json!({"message": "service unavailable"}),
                location: None,
            },
            ProviderHttpResponse {
                status: 429,
                body: Value::Null,
                location: None,
            },
            ProviderHttpResponse {
                status: 404,
                body: Value::Null,
                location: None,
            },
        ]));
        let gitea = GiteaActionsProvider::new(Some(gitea_transport), Some(gitea_resolver));
        let dispatch = gitea.trigger(&gitea_req).await.expect("trigger");
        let unavailable = gitea
            .poll(&gitea_req, &dispatch.handle)
            .await
            .expect_err("503 must be rejected");
        assert!(
            matches!(&unavailable, ProviderError::Rejected(code) if code == "http_status_503"),
            "{unavailable:?}"
        );
        assert!(unavailable.is_transient_observation_failure());
        let rate_limited = gitea
            .poll(&gitea_req, &dispatch.handle)
            .await
            .expect_err("429 must be rejected");
        assert!(rate_limited.is_transient_observation_failure());
        let not_found = gitea
            .poll(&gitea_req, &dispatch.handle)
            .await
            .expect_err("404 must be rejected");
        assert!(!not_found.is_transient_observation_failure());

        let webhook_resolver = Arc::new(MapSecretResolver::new([(
            "secret://atrium/webhook-hmac".to_owned(),
            "TEST_WEBHOOK_SECRET".to_owned(),
        )]));
        let webhook_req = request(
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "image_repository": "registry.example.invalid/atrium/orchid",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
            Some("v1.2.3"),
        );
        let webhook_transport = Arc::new(RecordingTransport::new(vec![
            response(json!({"run_id": "run-1"})),
            ProviderHttpResponse {
                status: 502,
                body: json!({"message": "bad gateway"}),
                location: None,
            },
            ProviderHttpResponse {
                status: 400,
                body: Value::Null,
                location: None,
            },
        ]));
        let webhook = GenericWebhookProvider::new(Some(webhook_transport), Some(webhook_resolver));
        let dispatch = webhook.trigger(&webhook_req).await.expect("trigger");
        let unavailable = webhook
            .poll(&webhook_req, &dispatch.handle)
            .await
            .expect_err("502 must be rejected");
        assert!(
            matches!(&unavailable, ProviderError::Rejected(code) if code == "http_status_502"),
            "{unavailable:?}"
        );
        assert!(unavailable.is_transient_observation_failure());
        let rejected = webhook
            .poll(&webhook_req, &dispatch.handle)
            .await
            .expect_err("400 must be rejected");
        assert!(!rejected.is_transient_observation_failure());
    }
}

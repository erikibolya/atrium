//! Bounded plain-HTTP/1.1 JSON client for the Atrium worker protocol.
//!
//! The P2 transport speaks HTTP/1.1 over a Tokio `TcpStream` to the configured loopback/local
//! server: no TLS stack, redirects, proxies or connection reuse. `Authorization` and lease/event
//! secrets are never logged or included in error values; response bodies are size-capped and
//! error envelopes map to typed client errors (426 protocol mismatch, 401/403 auth, 409
//! `lease_lost`/conflict, 429 retry-after).

use std::collections::HashMap;
use std::fmt;
use std::fmt::Write as _;
use std::time::Duration;

use atrium_contracts::common::HEADER_ATRIUM_PROTOCOL;
use atrium_contracts::ids::{CommandId, LeaseId, WorkerId};
use atrium_contracts::lifecycle::{
    WorkerDeleteCleanupClaimRequest, WorkerDeleteCleanupClaimResponse,
    WorkerDeleteCleanupJobDispatch, WorkerDeleteCleanupResultRequest,
    WorkerDeleteCleanupResultResponse,
};
use atrium_contracts::updates::{
    WorkerCheckoutSyncClaimRequest, WorkerCheckoutSyncClaimResponse, WorkerCheckoutSyncJobDispatch,
    WorkerCheckoutSyncResultRequest, WorkerCheckoutSyncResultResponse, WorkerUpdateClaimRequest,
    WorkerUpdateJobDispatch, WorkerUpdateJobResponse, WorkerUpdateStateReport,
    WorkerUpdateStateResponse,
};
use atrium_contracts::worker::{
    ClaimRequest, ClaimResponse, CommandResultRequest, CommandResultResponse, HeartbeatRequest,
    HeartbeatResponse, LeaseExtendRequest, LeaseExtendResponse, RegisterRequest, RegisterResponse,
    WORKER_PROTOCOL_VERSION, WorkerEventBatchRequest, WorkerEventBatchResponse,
};
use atrium_core::redaction::RedactionConfig;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use url::Url;

use crate::config::{SecretToken, WorkerConfig, worker_version};
use crate::net::{self, BoxedIo, ConnectError};
use crate::protocol::{
    PATH_CHECKOUT_SYNC_CLAIM, PATH_CLAIM, PATH_DELETE_CLEANUP_CLAIM, PATH_HEARTBEAT, PATH_REGISTER,
    PATH_UPDATE_JOBS_CLAIM, checkout_sync_result_path, command_events_path, command_result_path,
    delete_cleanup_result_path, lease_heartbeat_path, update_job_state_path,
};

/// Default TCP connect timeout for worker protocol requests.
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// Default per-request timeout for worker protocol requests.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// Default maximum HTTP response header bytes accepted.
pub const DEFAULT_MAX_HEADER_BYTES: usize = 64 * 1024;
/// Default maximum JSON response body bytes accepted.
pub const DEFAULT_MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const MAX_HEADER_LINE_BYTES: usize = 16 * 1024;
const MAX_CHUNK_LINE_BYTES: usize = 4 * 1024;
const MAX_ATTACHMENT_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// Typed worker protocol client errors. Messages never contain tokens or raw request headers.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ClientError {
    /// Server URL could not be parsed or is not supported.
    #[error("invalid server URL: {0}")]
    InvalidServerUrl(String),
    /// Request could not be encoded as JSON.
    #[error("failed to encode worker request")]
    Encode,
    /// Connect/write/read/protocol transport failure.
    #[error("worker transport error during {operation}: {message}")]
    Transport {
        /// Logical operation label.
        operation: &'static str,
        /// Redacted bounded diagnostic.
        message: String,
    },
    /// Server rejected the protocol version (426 `protocol_unsupported`).
    #[error("worker protocol version is not supported by the server: {message}")]
    ProtocolUnsupported {
        /// HTTP status.
        status: u16,
        /// Wire error code.
        code: String,
        /// Redacted server message.
        message: String,
    },
    /// Token authentication/authorization failed (401/403).
    #[error("worker request was not authorized ({status} {code}): {message}")]
    Auth {
        /// HTTP status.
        status: u16,
        /// Wire error code.
        code: String,
        /// Redacted server message.
        message: String,
    },
    /// Lease is expired, stale or owned by another worker (409 `lease_lost`).
    #[error("worker lease was lost: {message}")]
    LeaseLost {
        /// Redacted server message.
        message: String,
    },
    /// Rate limited (429), optionally with a retry-after hint in milliseconds.
    #[error("worker request was rate limited")]
    RateLimited {
        /// Suggested delay before retrying, in milliseconds.
        retry_after_ms: u64,
    },
    /// Idempotency/domain conflict (409 other than `lease_lost`).
    #[error("worker request conflicted ({code}): {message}")]
    Conflict {
        /// Wire error code.
        code: String,
        /// Redacted server message.
        message: String,
    },
    /// Any other typed API error response.
    #[error("worker request failed ({status} {code}): {message}")]
    Api {
        /// HTTP status.
        status: u16,
        /// Wire error code.
        code: String,
        /// Redacted server message.
        message: String,
        /// Optional retry hint in milliseconds.
        retry_after_ms: Option<u64>,
    },
    /// Response JSON could not be decoded or had an unexpected shape.
    #[error("worker response could not be decoded")]
    Decode,
}

impl ClientError {
    /// True for transient transport, rate-limit and server failures or an explicit retry hint.
    #[must_use]
    pub fn is_retryable(&self) -> bool {
        match self {
            Self::Transport { .. } | Self::RateLimited { .. } => true,
            Self::Api {
                status,
                code,
                retry_after_ms,
                ..
            } => {
                *status >= 500
                    || *status == 408
                    || (*status != 404 && retry_after_ms.is_some())
                    // A proxy with no backend during a server deploy returns a bare 404 without
                    // the API error envelope (`code == "unknown"`). Retrying idempotent worker
                    // calls avoids dropping results/events during the short restart gap.
                    || (*status == 404 && code == "unknown")
            }
            _ => false,
        }
    }

    /// True when the server rejected the worker token/authorization permanently.
    #[must_use]
    pub const fn is_auth_failure(&self) -> bool {
        matches!(self, Self::Auth { .. })
    }

    /// True when the server reported an unsupported protocol version (426).
    #[must_use]
    pub const fn is_protocol_unsupported(&self) -> bool {
        matches!(self, Self::ProtocolUnsupported { .. })
    }

    /// True when this is a 409 `lease_lost`.
    #[must_use]
    pub const fn is_lease_lost(&self) -> bool {
        matches!(self, Self::LeaseLost { .. })
    }

    /// Optional server retry hint in milliseconds.
    #[must_use]
    pub const fn retry_after_ms(&self) -> Option<u64> {
        match self {
            Self::RateLimited { retry_after_ms } => Some(*retry_after_ms),
            Self::Api { retry_after_ms, .. } => *retry_after_ms,
            _ => None,
        }
    }
}

/// Parsed loopback/local or HTTPS server endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerEndpoint {
    host: String,
    port: u16,
    tls: bool,
    base_path: String,
    url: String,
}

impl ServerEndpoint {
    /// Parses an `http://` or `https://host[:port][/base]` server URL.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::InvalidServerUrl`] for malformed URLs, credentials, query/fragment
    /// or schemes other than `http`/`https`.
    pub fn parse(raw: &str) -> Result<Self, ClientError> {
        let parsed = Url::parse(raw)
            .map_err(|_| ClientError::InvalidServerUrl("malformed URL".to_owned()))?;
        let tls = match parsed.scheme() {
            "http" => false,
            "https" => true,
            _ => {
                return Err(ClientError::InvalidServerUrl(
                    "only http:// and https:// server URLs are supported".to_owned(),
                ));
            }
        };
        let Some(host) = parsed.host_str() else {
            return Err(ClientError::InvalidServerUrl("missing host".to_owned()));
        };
        let host = host
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .unwrap_or(host);
        if !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err(ClientError::InvalidServerUrl(
                "credentials, query and fragment are not allowed".to_owned(),
            ));
        }
        let port = parsed
            .port_or_known_default()
            .unwrap_or(if tls { 443 } else { 80 });
        let base_path = parsed.path().trim_end_matches('/').to_owned();
        if !base_path.is_empty()
            && (!base_path.starts_with('/')
                || base_path.contains('\r')
                || base_path.contains('\n')
                || base_path.contains('\0'))
        {
            return Err(ClientError::InvalidServerUrl(
                "invalid base path".to_owned(),
            ));
        }
        Ok(Self {
            host: host.to_owned(),
            port,
            tls,
            base_path,
            url: raw.trim_end_matches('/').to_owned(),
        })
    }

    /// Original normalized server URL (no credentials).
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// True when the endpoint uses TLS (`https://`).
    #[must_use]
    pub const fn uses_tls(&self) -> bool {
        self.tls
    }

    /// Resolved host/port/TLS transport hint for other worker uploaders.
    #[must_use]
    pub fn transport(&self) -> (&str, u16, bool) {
        (&self.host, self.port, self.tls)
    }

    fn host_header(&self) -> String {
        let host = if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        let default_port = if self.tls { 443 } else { 80 };
        if self.port == default_port {
            host
        } else {
            format!("{host}:{}", self.port)
        }
    }

    fn target(&self, path: &str) -> String {
        format!("{}{}", self.base_path, path)
    }
}

/// Bounded HTTP JSON client for the worker protocol.
#[derive(Clone)]
pub struct WorkerClient {
    endpoint: ServerEndpoint,
    token: SecretToken,
    connect_timeout: Duration,
    request_timeout: Duration,
    max_header_bytes: usize,
    max_response_bytes: usize,
}

impl fmt::Debug for WorkerClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WorkerClient")
            .field("server_url", &self.endpoint.url)
            .field("token", &"[REDACTED]")
            .field("connect_timeout", &self.connect_timeout)
            .field("request_timeout", &self.request_timeout)
            .field("max_header_bytes", &self.max_header_bytes)
            .field("max_response_bytes", &self.max_response_bytes)
            .finish()
    }
}

struct RawResponse {
    status: u16,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl WorkerClient {
    /// Builds a client from validated worker configuration.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::InvalidServerUrl`] if the configured server URL is malformed.
    pub fn new(config: &WorkerConfig) -> Result<Self, ClientError> {
        Ok(Self {
            endpoint: ServerEndpoint::parse(config.server_url())?,
            token: config.token().clone(),
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            max_header_bytes: DEFAULT_MAX_HEADER_BYTES,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
        })
    }

    /// Builds a client directly from a server URL and agent token (used by tests/tools).
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::InvalidServerUrl`] if the URL is malformed.
    pub fn from_url_and_token(server_url: &str, token: SecretToken) -> Result<Self, ClientError> {
        Ok(Self {
            endpoint: ServerEndpoint::parse(server_url)?,
            token,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            max_header_bytes: DEFAULT_MAX_HEADER_BYTES,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
        })
    }

    /// Overrides connect/request timeouts and response caps (tests use short values).
    #[must_use]
    pub const fn with_limits(
        mut self,
        connect_timeout: Duration,
        request_timeout: Duration,
        max_header_bytes: usize,
        max_response_bytes: usize,
    ) -> Self {
        self.connect_timeout = connect_timeout;
        self.request_timeout = request_timeout;
        self.max_header_bytes = max_header_bytes;
        self.max_response_bytes = max_response_bytes;
        self
    }

    /// Returns the normalized server URL.
    #[must_use]
    pub fn server_url(&self) -> &str {
        self.endpoint.url()
    }

    /// Registers the worker (`POST /api/v1/worker/register`).
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] for transport, protocol, auth or API failures.
    pub async fn register(
        &self,
        request: &RegisterRequest,
    ) -> Result<RegisterResponse, ClientError> {
        post_json(self, "register", PATH_REGISTER, request).await
    }

    /// Sends a heartbeat (`POST /api/v1/worker/heartbeat`).
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] for transport, protocol, auth or API failures.
    pub async fn heartbeat(
        &self,
        request: &HeartbeatRequest,
    ) -> Result<HeartbeatResponse, ClientError> {
        post_json(self, "heartbeat", PATH_HEARTBEAT, request).await
    }

    pub(crate) async fn openai_sign_in(
        &self,
        report: &atrium_contracts::openai_signin::Report,
    ) -> Result<atrium_contracts::openai_signin::Directive, ClientError> {
        post_json(self, "worker sign-in", "/api/v1/worker/openai", report).await
    }

    /// Claims one command or returns `None` on `204 No Content`.
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] for transport, protocol, auth or API failures.
    pub async fn claim(
        &self,
        request: &ClaimRequest,
    ) -> Result<Option<ClaimResponse>, ClientError> {
        let body = serde_json::to_vec(request).map_err(|_| ClientError::Encode)?;
        let response = self.send_raw("POST", PATH_CLAIM, Some(&body)).await?;
        if response.status == 204 {
            return Ok(None);
        }
        if (200..300).contains(&response.status) {
            let parsed = serde_json::from_slice::<ClaimResponse>(&response.body)
                .map_err(|_| ClientError::Decode)?;
            return Ok(Some(parsed));
        }
        Err(map_api_error(&response, "claim"))
    }

    /// Renews one lease (`POST /api/v1/worker/leases/{lease_id}/heartbeat`).
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] including [`ClientError::LeaseLost`] on stale leases.
    pub async fn renew_lease(
        &self,
        lease_id: LeaseId,
        request: &LeaseExtendRequest,
    ) -> Result<LeaseExtendResponse, ClientError> {
        self.renew_lease_for_phase(lease_id, request, None).await
    }

    /// Renews one lease while naming the model phase being authorized (`agent`/`reviewer`).
    ///
    /// The server requires an active reservation that covers the named phase so an insufficient
    /// agent-only reservation cannot authorize a reviewer model call.
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] including [`ClientError::LeaseLost`] on stale leases.
    pub async fn renew_lease_for_phase(
        &self,
        lease_id: LeaseId,
        request: &LeaseExtendRequest,
        phase: Option<&str>,
    ) -> Result<LeaseExtendResponse, ClientError> {
        let mut path = lease_heartbeat_path(&lease_id.to_string());
        if let Some(phase) = phase {
            path.push_str("?phase=");
            path.push_str(phase);
        }
        post_json(self, "lease_heartbeat", &path, request).await
    }

    /// Appends one idempotent worker event batch.
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] including [`ClientError::LeaseLost`] on stale leases.
    pub async fn append_events(
        &self,
        command_id: CommandId,
        request: &WorkerEventBatchRequest,
    ) -> Result<WorkerEventBatchResponse, ClientError> {
        let path = command_events_path(&command_id.to_string());
        let ack: WorkerEventBatchResponse =
            post_json(self, "command_events", &path, request).await?;
        if request
            .events
            .last()
            .is_some_and(|last| ack.accepted_up_to < last.worker_seq)
        {
            return Err(ClientError::Transport {
                operation: "command_events",
                message: "incomplete event acknowledgement".to_owned(),
            });
        }
        Ok(ack)
    }

    pub(crate) async fn report_quota(
        &self,
        command_id: CommandId,
        report: &atrium_contracts::quota::Report,
    ) -> Result<(), ClientError> {
        post_json(
            self,
            "quota",
            &format!("/api/v1/worker/commands/{command_id}/quota"),
            report,
        )
        .await
    }

    /// Submits one idempotent command result.
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] including [`ClientError::LeaseLost`] on stale leases.
    pub async fn submit_result(
        &self,
        command_id: CommandId,
        request: &CommandResultRequest,
    ) -> Result<CommandResultResponse, ClientError> {
        let path = command_result_path(&command_id.to_string());
        post_json(self, "command_result", &path, request).await
    }

    /// Claims or re-delivers the active signed update job for this worker
    /// (`POST /api/v1/worker/update-jobs/claim`), or returns `None` on `204 No Content`.
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] for transport, auth/scope, protocol or API failures.
    pub async fn claim_update_job(
        &self,
        worker_id: WorkerId,
    ) -> Result<Option<WorkerUpdateJobDispatch>, ClientError> {
        self.claim_expected_update_job(worker_id, None).await
    }

    pub(crate) async fn claim_expected_update_job(
        &self,
        worker_id: WorkerId,
        expected_job_id: Option<&str>,
    ) -> Result<Option<WorkerUpdateJobDispatch>, ClientError> {
        let request = WorkerUpdateClaimRequest {
            worker_id,
            expected_job_id: expected_job_id.map(str::to_owned),
        };
        let body = serde_json::to_vec(&request).map_err(|_| ClientError::Encode)?;
        let response = self
            .send_raw("POST", PATH_UPDATE_JOBS_CLAIM, Some(&body))
            .await?;
        if response.status == 204 {
            return Ok(None);
        }
        if (200..300).contains(&response.status) {
            let parsed = serde_json::from_slice::<WorkerUpdateJobResponse>(&response.body)
                .map_err(|_| ClientError::Decode)?;
            return Ok(Some(parsed.job));
        }
        Err(map_api_error(&response, "update_job_claim"))
    }

    /// Reports an idempotent typed update job lifecycle state
    /// (`POST /api/v1/worker/update-jobs/{job_id}/state`).
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] for transport, auth/scope, conflict or API failures.
    pub async fn report_update_state(
        &self,
        job_id: &str,
        report: &WorkerUpdateStateReport,
    ) -> Result<WorkerUpdateStateResponse, ClientError> {
        if job_id.is_empty()
            || job_id.len() > 64
            || !job_id
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
        {
            return Err(ClientError::InvalidServerUrl(
                "invalid update job id".to_owned(),
            ));
        }
        let path = update_job_state_path(job_id);
        post_json(self, "update_job_state", &path, report).await
    }

    pub(crate) async fn claim_chat(
        &self,
        worker_id: WorkerId,
    ) -> Result<Option<atrium_contracts::capture_chat::Job>, ClientError> {
        post_json(
            self,
            "capture_chat_claim",
            "/api/v1/worker/capture-chat/claim",
            &atrium_contracts::capture_chat::Claim { worker_id },
        )
        .await
    }
    pub(crate) async fn finish_chat(
        &self,
        body: &atrium_contracts::capture_chat::Completion,
    ) -> Result<bool, ClientError> {
        post_json(
            self,
            "capture_chat_result",
            "/api/v1/worker/capture-chat/result",
            body,
        )
        .await
    }

    /// Claims the next eligible checkout sync job for this worker's allowed projects
    /// (`POST /api/v1/worker/checkout-sync/claim`), or returns `None` on `204 No Content`.
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] for transport, auth/scope, protocol or API failures.
    pub async fn claim_checkout_sync(
        &self,
        worker_id: WorkerId,
    ) -> Result<Option<WorkerCheckoutSyncJobDispatch>, ClientError> {
        let request = WorkerCheckoutSyncClaimRequest {
            worker_id,
            protected_integration_v1: true,
        };
        let body = serde_json::to_vec(&request).map_err(|_| ClientError::Encode)?;
        let response = self
            .send_raw("POST", PATH_CHECKOUT_SYNC_CLAIM, Some(&body))
            .await?;
        if response.status == 204 {
            return Ok(None);
        }
        if (200..300).contains(&response.status) {
            let parsed = serde_json::from_slice::<WorkerCheckoutSyncClaimResponse>(&response.body)
                .map_err(|_| ClientError::Decode)?;
            return Ok(Some(parsed.job));
        }
        Err(map_api_error(&response, "checkout_sync_claim"))
    }

    /// Reports an idempotent typed checkout sync result
    /// (`POST /api/v1/worker/checkout-sync/{job_id}/result`).
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] for transport, auth/scope, conflict or API failures.
    pub async fn submit_checkout_sync_result(
        &self,
        job_id: &str,
        result: &WorkerCheckoutSyncResultRequest,
    ) -> Result<WorkerCheckoutSyncResultResponse, ClientError> {
        if job_id.is_empty()
            || job_id.len() > 64
            || !job_id
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
        {
            return Err(ClientError::InvalidServerUrl(
                "invalid checkout sync job id".to_owned(),
            ));
        }
        let path = checkout_sync_result_path(job_id);
        post_json(self, "checkout_sync_result", &path, result).await
    }

    /// Claims the next queued permanent-delete workspace cleanup job for this worker
    /// (`POST /api/v1/worker/delete-cleanup/claim`), or returns `None` on `204 No Content`.
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] for transport, auth/scope, protocol or API failures.
    pub async fn claim_delete_cleanup(
        &self,
        worker_id: WorkerId,
    ) -> Result<Option<WorkerDeleteCleanupJobDispatch>, ClientError> {
        let request = WorkerDeleteCleanupClaimRequest { worker_id };
        let body = serde_json::to_vec(&request).map_err(|_| ClientError::Encode)?;
        let response = self
            .send_raw("POST", PATH_DELETE_CLEANUP_CLAIM, Some(&body))
            .await?;
        if response.status == 204 {
            return Ok(None);
        }
        if (200..300).contains(&response.status) {
            let parsed = serde_json::from_slice::<WorkerDeleteCleanupClaimResponse>(&response.body)
                .map_err(|_| ClientError::Decode)?;
            return Ok(Some(parsed.job));
        }
        Err(map_api_error(&response, "delete_cleanup_claim"))
    }

    /// Reports an idempotent permanent-delete workspace cleanup result
    /// (`POST /api/v1/worker/delete-cleanup/{job_id}/result`).
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] for transport, auth/scope, conflict or API failures.
    pub async fn submit_delete_cleanup_result(
        &self,
        job_id: &str,
        result: &WorkerDeleteCleanupResultRequest,
    ) -> Result<WorkerDeleteCleanupResultResponse, ClientError> {
        if job_id.is_empty()
            || job_id.len() > 64
            || !job_id
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
        {
            return Err(ClientError::InvalidServerUrl(
                "invalid delete cleanup job id".to_owned(),
            ));
        }
        let path = delete_cleanup_result_path(job_id);
        post_json(self, "delete_cleanup_result", &path, result).await
    }

    /// Downloads one intake attachment through the worker artifact endpoint.
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] for transport, auth, API or size failures.
    pub async fn download_artifact(
        &self,
        artifact_id: atrium_contracts::ids::ArtifactId,
    ) -> Result<Vec<u8>, ClientError> {
        let path = format!("/api/v1/worker/artifacts/{}", artifact_id.as_uuid());
        let response = self
            .send_raw_with_limit("GET", &path, None, MAX_ATTACHMENT_RESPONSE_BYTES)
            .await?;
        if (200..300).contains(&response.status) {
            return Ok(response.body);
        }
        Err(map_api_error(&response, "artifact_download"))
    }

    async fn send_raw(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
    ) -> Result<RawResponse, ClientError> {
        self.send_raw_with_limit(method, path, body, self.max_response_bytes)
            .await
    }

    async fn send_raw_with_limit(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        max_response_bytes: usize,
    ) -> Result<RawResponse, ClientError> {
        let target = self.endpoint.target(path);
        if target.contains('\r') || target.contains('\n') || target.contains('\0') {
            return Err(ClientError::Transport {
                operation: "request",
                message: "invalid request target".to_owned(),
            });
        }
        let stream = net::connect(
            &self.endpoint.host,
            self.endpoint.port,
            self.endpoint.tls,
            self.connect_timeout,
        )
        .await
        .map_err(|error| match error {
            ConnectError::Timeout => ClientError::Transport {
                operation: "connect",
                message: "connection timed out".to_owned(),
            },
            ConnectError::Tls | ConnectError::InvalidHost => ClientError::Transport {
                operation: "connect",
                message: "TLS connection to server failed".to_owned(),
            },
            ConnectError::Connect => ClientError::Transport {
                operation: "connect",
                message: "could not connect to server".to_owned(),
            },
        })?;
        let mut head = String::new();
        let _ = write!(head, "{method} {target} HTTP/1.1\r\n");
        let _ = write!(head, "Host: {}\r\n", self.endpoint.host_header());
        let _ = write!(head, "Accept: application/json\r\n");
        let _ = write!(head, "User-Agent: atrium-worker/{}\r\n", worker_version());
        let _ = write!(
            head,
            "{HEADER_ATRIUM_PROTOCOL}: {WORKER_PROTOCOL_VERSION}\r\n"
        );
        let _ = write!(
            head,
            "Authorization: Bearer {}\r\n",
            self.token.expose_secret()
        );
        let _ = write!(head, "Connection: close\r\n");
        if let Some(body) = body {
            let _ = write!(head, "Content-Type: application/json\r\n");
            let _ = write!(head, "Content-Length: {}\r\n", body.len());
        }
        head.push_str("\r\n");

        let exchange = async {
            let mut stream = stream;
            stream
                .write_all(head.as_bytes())
                .await
                .map_err(|_| ClientError::Transport {
                    operation: "write",
                    message: "failed to write request".to_owned(),
                })?;
            if let Some(body) = body {
                stream
                    .write_all(body)
                    .await
                    .map_err(|_| ClientError::Transport {
                        operation: "write",
                        message: "failed to write request body".to_owned(),
                    })?;
            }
            stream.flush().await.map_err(|_| ClientError::Transport {
                operation: "write",
                message: "failed to flush request".to_owned(),
            })?;
            self.read_response(stream, max_response_bytes).await
        };
        tokio::time::timeout(self.request_timeout, exchange)
            .await
            .map_err(|_| ClientError::Transport {
                operation: "request",
                message: "request timed out".to_owned(),
            })?
    }

    #[allow(clippy::too_many_lines)]
    async fn read_response(
        &self,
        stream: BoxedIo,
        max_response_bytes: usize,
    ) -> Result<RawResponse, ClientError> {
        let mut reader = BufReader::new(stream);
        let mut header_bytes = 0usize;
        let (status, headers) = loop {
            let status_line = read_line_bounded(&mut reader, MAX_HEADER_LINE_BYTES)
                .await
                .map_err(|message| ClientError::Transport {
                    operation: "read",
                    message,
                })?;
            header_bytes = header_bytes.saturating_add(status_line.len());
            if header_bytes > self.max_header_bytes {
                return Err(ClientError::Transport {
                    operation: "read",
                    message: "response headers exceeded cap".to_owned(),
                });
            }
            if status_line.is_empty() {
                return Err(ClientError::Transport {
                    operation: "read",
                    message: "connection closed before status line".to_owned(),
                });
            }
            let text = String::from_utf8_lossy(&status_line);
            let status = parse_status_line(text.trim())?;
            let mut headers = HashMap::new();
            loop {
                let line = read_line_bounded(&mut reader, MAX_HEADER_LINE_BYTES)
                    .await
                    .map_err(|message| ClientError::Transport {
                        operation: "read",
                        message,
                    })?;
                header_bytes = header_bytes.saturating_add(line.len());
                if header_bytes > self.max_header_bytes {
                    return Err(ClientError::Transport {
                        operation: "read",
                        message: "response headers exceeded cap".to_owned(),
                    });
                }
                if line.is_empty() {
                    return Err(ClientError::Transport {
                        operation: "read",
                        message: "connection closed before headers completed".to_owned(),
                    });
                }
                if line == b"\r\n" || line == b"\n" {
                    break;
                }
                let text = String::from_utf8_lossy(&line);
                let trimmed = text.trim_end_matches(['\r', '\n']);
                if let Some((name, value)) = trimmed.split_once(':') {
                    headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
                }
            }
            if (100..200).contains(&status) {
                continue;
            }
            break (status, headers);
        };
        let body = if status == 204 || status == 304 {
            Vec::new()
        } else if headers.get("transfer-encoding").is_some_and(|value| {
            value
                .split(',')
                .any(|part| part.trim().eq_ignore_ascii_case("chunked"))
        }) {
            self.read_chunked_body(&mut reader, max_response_bytes)
                .await?
        } else if let Some(length) = headers.get("content-length") {
            let length = length
                .trim()
                .parse::<u64>()
                .map_err(|_| ClientError::Transport {
                    operation: "read",
                    message: "invalid Content-Length header".to_owned(),
                })?;
            let length = usize::try_from(length).unwrap_or(usize::MAX);
            if length > max_response_bytes {
                return Err(ClientError::Transport {
                    operation: "read",
                    message: "response body exceeded cap".to_owned(),
                });
            }
            let mut body = vec![0u8; length];
            if let Err(error) = reader.read_exact(&mut body).await {
                return Err(ClientError::Transport {
                    operation: "read",
                    message: format!("failed to read response body ({})", error.kind()),
                });
            }
            body
        } else {
            let mut body = Vec::new();
            let mut chunk = vec![0u8; 8192];
            loop {
                let read = reader
                    .read(&mut chunk)
                    .await
                    .map_err(|_| ClientError::Transport {
                        operation: "read",
                        message: "failed to read response body".to_owned(),
                    })?;
                if read == 0 {
                    break;
                }
                if body.len().saturating_add(read) > max_response_bytes {
                    return Err(ClientError::Transport {
                        operation: "read",
                        message: "response body exceeded cap".to_owned(),
                    });
                }
                body.extend_from_slice(&chunk[..read]);
            }
            body
        };
        Ok(RawResponse {
            status,
            headers,
            body,
        })
    }

    async fn read_chunked_body(
        &self,
        reader: &mut BufReader<BoxedIo>,
        max_response_bytes: usize,
    ) -> Result<Vec<u8>, ClientError> {
        let mut body = Vec::new();
        loop {
            let line = read_line_bounded(reader, MAX_CHUNK_LINE_BYTES)
                .await
                .map_err(|message| ClientError::Transport {
                    operation: "read",
                    message,
                })?;
            let text = String::from_utf8_lossy(&line);
            let size_text = text.trim().split(';').next().unwrap_or("").trim();
            let size = u64::from_str_radix(size_text, 16).map_err(|_| ClientError::Transport {
                operation: "read",
                message: "invalid chunk size".to_owned(),
            })?;
            if size == 0 {
                loop {
                    let trailer = read_line_bounded(reader, MAX_CHUNK_LINE_BYTES)
                        .await
                        .map_err(|message| ClientError::Transport {
                            operation: "read",
                            message,
                        })?;
                    if trailer.is_empty() || trailer == b"\r\n" || trailer == b"\n" {
                        break;
                    }
                }
                break;
            }
            let size = usize::try_from(size).unwrap_or(usize::MAX);
            if body.len().saturating_add(size) > max_response_bytes {
                return Err(ClientError::Transport {
                    operation: "read",
                    message: "response body exceeded cap".to_owned(),
                });
            }
            let start = body.len();
            body.resize(start.saturating_add(size), 0);
            reader
                .read_exact(&mut body[start..])
                .await
                .map_err(|_| ClientError::Transport {
                    operation: "read",
                    message: "connection closed inside chunked body".to_owned(),
                })?;
            let terminator = read_line_bounded(reader, MAX_CHUNK_LINE_BYTES)
                .await
                .map_err(|message| ClientError::Transport {
                    operation: "read",
                    message,
                })?;
            if !terminator.is_empty() && terminator != b"\r\n" && terminator != b"\n" {
                return Err(ClientError::Transport {
                    operation: "read",
                    message: "malformed chunk terminator".to_owned(),
                });
            }
        }
        Ok(body)
    }
}

fn parse_status_line(line: &str) -> Result<u16, ClientError> {
    let mut parts = line.split_whitespace();
    let version = parts.next().ok_or_else(|| ClientError::Transport {
        operation: "read",
        message: "missing HTTP version".to_owned(),
    })?;
    if !version.starts_with("HTTP/1.") {
        return Err(ClientError::Transport {
            operation: "read",
            message: "unsupported HTTP version".to_owned(),
        });
    }
    parts
        .next()
        .ok_or_else(|| ClientError::Transport {
            operation: "read",
            message: "missing HTTP status".to_owned(),
        })?
        .parse::<u16>()
        .map_err(|_| ClientError::Transport {
            operation: "read",
            message: "invalid HTTP status".to_owned(),
        })
}

async fn read_line_bounded<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let available = reader
            .fill_buf()
            .await
            .map_err(|error| format!("read failed ({})", error.kind()))?;
        if available.is_empty() {
            return Ok(out);
        }
        let newline = available.iter().position(|&byte| byte == b'\n');
        let take = newline.map_or(available.len(), |position| position + 1);
        if out.len().saturating_add(take) > max_bytes {
            return Err("HTTP line exceeded cap".to_owned());
        }
        out.extend_from_slice(&available[..take]);
        reader.consume(take);
        if newline.is_some() {
            return Ok(out);
        }
    }
}

async fn post_json<T, B>(
    client: &WorkerClient,
    operation: &'static str,
    path: &str,
    request: &B,
) -> Result<T, ClientError>
where
    T: DeserializeOwned,
    B: Serialize,
{
    let body = serde_json::to_vec(request).map_err(|_| ClientError::Encode)?;
    let response = client.send_raw("POST", path, Some(&body)).await?;
    if (200..300).contains(&response.status) {
        serde_json::from_slice::<T>(&response.body).map_err(|_| ClientError::Decode)
    } else {
        Err(map_api_error(&response, operation))
    }
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;

    #[test]
    fn only_a_confirmed_busy_delivery_can_retry_a_conflict() {
        let response = |code: &str, retryable: bool, delay: Option<u64>| RawResponse {
            status: 409,
            headers: HashMap::from([("retry-after".to_owned(), "1".to_owned())]),
            body: serde_json::to_vec(&serde_json::json!({"error":{
                "code":code,"retryable":retryable,"details":{"retry_after_ms":delay}
            }}))
            .unwrap(),
        };
        let busy = response("conflict", true, Some(250));
        for operation in [
            "claim",
            "heartbeat",
            "update_job_claim",
            "checkout_sync_claim",
        ] {
            assert!(
                !map_api_error(&busy, operation).is_retryable(),
                "{operation}"
            );
        }
        for operation in [
            "command_events",
            "command_result",
            "lease_heartbeat",
            "checkout_sync_result",
            "quota",
        ] {
            for other in [
                response("conflict", false, Some(250)),
                response("conflict", true, None),
                response("conflict", true, Some(0)),
                response("lease_lost", true, Some(250)),
                response("idempotency_conflict", true, Some(250)),
                response("budget_exhausted", true, Some(250)),
            ] {
                assert!(
                    !map_api_error(&other, operation).is_retryable(),
                    "{operation}"
                );
            }
            let error = map_api_error(&busy, operation);
            assert!(error.is_retryable(), "{operation}");
            assert_eq!(error.retry_after_ms(), Some(250));
        }
    }

    #[test]
    fn server_endpoint_validates_http_https_and_base_paths() {
        let plain = ServerEndpoint::parse("http://127.0.0.1:8080").expect("plain");
        assert!(!plain.uses_tls());
        assert_eq!(plain.transport(), ("127.0.0.1", 8080, false));
        assert_eq!(plain.url(), "http://127.0.0.1:8080");

        let https = ServerEndpoint::parse("https://atrium.example.test").expect("https");
        assert!(https.uses_tls());
        assert_eq!(https.transport(), ("atrium.example.test", 443, true));
        assert_eq!(https.host_header(), "atrium.example.test");

        let https_port = ServerEndpoint::parse("https://atrium.example.test:8443/base/")
            .expect("https with port/base");
        assert_eq!(https_port.transport(), ("atrium.example.test", 8443, true));
        assert_eq!(https_port.host_header(), "atrium.example.test:8443");
        assert_eq!(
            https_port.target("/api/v1/worker/register"),
            "/base/api/v1/worker/register"
        );

        let http_default =
            ServerEndpoint::parse("http://atrium.example.test").expect("http default");
        assert_eq!(http_default.transport(), ("atrium.example.test", 80, false));
        assert_eq!(http_default.host_header(), "atrium.example.test");

        for invalid in [
            "ftp://127.0.0.1:8080",
            "https://user:secret@example.test",
            "https://example.test?token=secret",
            "https://example.test#fragment",
            "https://",
            "not-a-url",
            "http://:8080",
        ] {
            assert!(
                ServerEndpoint::parse(invalid).is_err(),
                "expected invalid server URL: {invalid:?}"
            );
        }
    }

    #[test]
    fn server_endpoint_tracks_tls_for_https_ip_hosts_and_ipv6() {
        let ipv4 = ServerEndpoint::parse("https://127.0.0.1:8443").expect("ipv4");
        assert!(ipv4.uses_tls());
        let ipv6 = ServerEndpoint::parse("https://[::1]:8443").expect("ipv6");
        assert_eq!(ipv6.transport(), ("::1", 8443, true));
        assert_eq!(ipv6.host_header(), "[::1]:8443");
    }

    #[test]
    fn proxy_gap_404_is_retryable_but_api_not_found_is_not() {
        let proxy_gap = ClientError::Api {
            status: 404,
            code: "unknown".to_owned(),
            message: "server returned an error".to_owned(),
            retry_after_ms: None,
        };
        assert!(proxy_gap.is_retryable());
        let api_missing = ClientError::Api {
            status: 404,
            code: "not_found".to_owned(),
            message: "Resource not found.".to_owned(),
            retry_after_ms: None,
        };
        assert!(!api_missing.is_retryable());
        let server_error = ClientError::Api {
            status: 503,
            code: "dependency_unavailable".to_owned(),
            message: "unavailable".to_owned(),
            retry_after_ms: None,
        };
        assert!(server_error.is_retryable());
    }
}

/// A proxy's Retry-After header alone cannot prove that a write rolled back.
/// The application must explicitly identify a transient conflict and delay.
pub(crate) fn delivery_retry_ms(response: &serde_json::Value) -> Option<u64> {
    let error = response.get("error")?;
    if error["code"] != "conflict" || error["retryable"] != true {
        return None;
    }
    error["details"]["retry_after_ms"]
        .as_u64()
        .filter(|ms| *ms > 0)
}

fn map_api_error(response: &RawResponse, operation: &'static str) -> ClientError {
    let redactor = RedactionConfig::default().with_max_chars(512);
    let parsed = serde_json::from_slice::<serde_json::Value>(&response.body).ok();
    let error = parsed
        .as_ref()
        .and_then(|value| value.get("error"))
        .or(parsed.as_ref());
    let code = error
        .and_then(|value| value.get("code"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown")
        .to_owned();
    let message = error
        .and_then(|value| value.get("message"))
        .and_then(serde_json::Value::as_str)
        .map_or_else(
            || "server returned an error".to_owned(),
            |text| redactor.redact_text(text),
        );
    let retry_after_ms = error
        .and_then(|value| value.get("details"))
        .and_then(|details| details.get("retry_after_ms"))
        .and_then(serde_json::Value::as_u64)
        .or_else(|| {
            response
                .headers
                .get("retry-after")
                .and_then(|value| value.trim().parse::<u64>().ok())
                .map(|seconds| seconds.saturating_mul(1_000))
        });
    if response.status == 426 || code == "protocol_unsupported" {
        return ClientError::ProtocolUnsupported {
            status: response.status,
            code,
            message,
        };
    }
    if response.status == 409 && code == "lease_lost" {
        return ClientError::LeaseLost { message };
    }
    if response.status == 429 {
        return ClientError::RateLimited {
            retry_after_ms: retry_after_ms.unwrap_or(1_000),
        };
    }
    if response.status == 401 || response.status == 403 {
        return ClientError::Auth {
            status: response.status,
            code,
            message,
        };
    }
    // Delivery repeats the same request under the original lease. A claim
    // can start new work and must never inherit this policy.
    if response.status == 409
        && (!matches!(
            operation,
            "command_events"
                | "command_result"
                | "lease_heartbeat"
                | "checkout_sync_result"
                | "quota"
        ) || parsed.as_ref().and_then(delivery_retry_ms).is_none())
    {
        return ClientError::Conflict { code, message };
    }
    ClientError::Api {
        status: response.status,
        code,
        message,
        retry_after_ms,
    }
}

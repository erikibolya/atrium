//! Rust-side SSE stream proxy for Atrium Desktop (P6-01 transport + P6-02 support).
//!
//! The WebView cannot open `EventSource` with an `Authorization` header and must never hold the
//! token. `events_open` validates the request, opens the authenticated streaming request with
//! reqwest, forwards raw UTF-8 chunks immediately over a Tauri `Channel` (no line buffering in
//! Rust; the TypeScript SSE parser handles chunk boundaries, `Last-Event-ID`, replay, gap
//! detection and `stream.reset`), and `events_close` aborts the task. `Last-Event-ID` is sent as a
//! header, never a credential in a URL. Revocation is enforced by the server closing the stream;
//! the client's next reconnect receives 401 and clears credentials/caches.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use reqwest::header::{ACCEPT, CACHE_CONTROL};
use reqwest::{Client, Response};
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;

use crate::api::{auth_headers, error_from_response, ApiErrorPayload};
use crate::auth::StoredCredential;
use crate::identity::{account_changed, AccountScope};
use crate::security::resolve_api_url;

/// Maximum SSE stream id length.
pub const MAX_STREAM_ID_LEN: usize = 128;

/// Messages forwarded over the Tauri channel to the WebView SSE parser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SseStreamMessage {
    /// Upstream stream accepted with HTTP status.
    Opened {
        /// Upstream HTTP status (always 2xx here).
        status: u16,
    },
    /// Raw UTF-8 text chunk exactly as received from the upstream stream.
    Chunk {
        /// Valid UTF-8 fragment (may split lines or fields).
        data: String,
    },
    /// Upstream stream ended normally/abruptly.
    Closed {
        /// Upstream status of the stream.
        status: u16,
    },
    /// Stream error after headers were sent; the client reconnects with backoff.
    Error {
        /// Typed error payload.
        error: ApiErrorPayload,
    },
}

/// WebView request to open an authenticated SSE stream.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SseOpenRequest {
    /// Client-generated stream id used for cancellation (`events_close`).
    pub stream_id: String,
    /// Profile whose credential is used.
    pub profile_id: String,
    /// Validated API path (`/api/v1/projects/{id}/events`, `/api/v1/events`, ...).
    pub path: String,
    /// Last applied sequence number, sent as `Last-Event-ID` (never in the URL).
    #[serde(default)]
    pub last_event_id: Option<u64>,
}

/// Validates a stream id (`[A-Za-z0-9:_-]{1,128}`).
pub fn validate_stream_id(raw: &str) -> Result<(), ApiErrorPayload> {
    if raw.is_empty() || raw.len() > MAX_STREAM_ID_LEN {
        return Err(ApiErrorPayload::new(
            "invalid_stream_id",
            "Stream id is empty or too long.",
        ));
    }
    if !raw
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ':' | '_' | '-'))
    {
        return Err(ApiErrorPayload::new(
            "invalid_stream_id",
            "Stream id contains disallowed characters.",
        ));
    }
    Ok(())
}

/// Validates an SSE API path and resolves it against the profile origin.
pub fn resolve_sse_url(base_url: &str, path: &str) -> Result<url::Url, ApiErrorPayload> {
    let url = resolve_api_url(base_url, path)?;
    let path_only = url.path();
    let is_events = path_only == "/api/v1/events"
        || path_only.ends_with("/events")
            && (path_only.starts_with("/api/v1/projects/")
                || path_only.starts_with("/api/v1/me/")
                || path_only.starts_with("/api/v1/runs/"));
    if !is_events {
        return Err(ApiErrorPayload::new(
            "invalid_path",
            "SSE streams must use a documented events endpoint.",
        ));
    }
    if url
        .query()
        .is_some_and(|query| query.contains("token") || query.contains("auth"))
    {
        return Err(ApiErrorPayload::new(
            "invalid_path",
            "Credentials must not be passed in stream URLs.",
        ));
    }
    Ok(url)
}

/// Opens an authenticated SSE response. Non-2xx responses become typed errors.
pub async fn open_sse(
    client: &Client,
    base_url: &str,
    credential: &StoredCredential,
    path: &str,
    last_event_id: Option<u64>,
) -> Result<Response, ApiErrorPayload> {
    let url = resolve_sse_url(base_url, path)?;
    let mut builder = client
        .get(url)
        .header(ACCEPT, "text/event-stream")
        .header(CACHE_CONTROL, "no-cache")
        .header("X-Accel-Buffering", "no");
    for (name, value) in auth_headers(credential, &reqwest::Method::GET)? {
        builder = builder.header(name, value);
    }
    if let Some(seq) = last_event_id {
        builder = builder.header("Last-Event-ID", seq.to_string());
    }
    let response = builder.send().await.map_err(|error| {
        if error.is_timeout() {
            ApiErrorPayload::new("timeout", "The event stream connection timed out.")
                .with_retryable(true)
        } else if error.is_connect() {
            ApiErrorPayload::new("network_error", "Could not connect to the event stream.")
                .with_retryable(true)
        } else {
            ApiErrorPayload::new("network_error", "The event stream request failed.")
                .with_retryable(true)
        }
    })?;
    let status = response.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(response);
    }
    let headers = response.headers().clone();
    let request_id = headers
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let retry_after_ms = headers
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(|seconds| seconds.saturating_mul(1000));
    let bytes = response.bytes().await.unwrap_or_default();
    let limited = &bytes[..bytes.len().min(64 * 1024)];
    let body = String::from_utf8_lossy(limited);
    let mut error = error_from_response(status, &body, request_id.as_deref());
    if let Some(retry_after_ms) = retry_after_ms {
        error.retryable = true;
        if error.message.is_empty() {
            error.message = format!("Retry after {retry_after_ms} ms.");
        }
    }
    Err(error)
}

/// Forwards upstream bytes as text chunks, then a `Closed` (or `Error`) message.
///
/// The sink returns `false` when the WebView channel is gone; the task then stops promptly.
pub async fn forward_sse<F>(response: Response, mut sink: F) -> u16
where
    F: FnMut(SseStreamMessage) -> bool,
{
    let status = response.status().as_u16();
    if !sink(SseStreamMessage::Opened { status }) {
        return status;
    }
    let mut stream = response.bytes_stream();
    // HTTP chunk boundaries can fall inside a multibyte code point. Keep the
    // unfinished bytes until the next chunk; never substitute characters in JSON.
    let mut pending = Vec::new();
    while let Some(item) = stream.next().await {
        match item {
            Ok(bytes) => {
                pending.extend_from_slice(&bytes);
                let valid = match std::str::from_utf8(&pending) {
                    Ok(text) => text,
                    Err(error) if error.error_len().is_none() => {
                        std::str::from_utf8(&pending[..error.valid_up_to()])
                            .expect("validated UTF-8 prefix")
                    }
                    Err(_) => break,
                };
                let count = valid.len();
                if count > 0
                    && !sink(SseStreamMessage::Chunk {
                        data: valid.to_owned(),
                    })
                {
                    return status;
                }
                pending.drain(..count);
            }
            Err(_) => {
                pending.clear();
                let _ = sink(SseStreamMessage::Error {
                    error: ApiErrorPayload::new(
                        "stream_error",
                        "The event stream was interrupted.",
                    )
                    .with_retryable(true),
                });
                break;
            }
        }
    }
    if !pending.is_empty() {
        let _ = sink(SseStreamMessage::Error {
            error: ApiErrorPayload::new("stream_error", "The event stream returned invalid UTF-8.")
                .with_retryable(true),
        });
    }
    let _ = sink(SseStreamMessage::Closed { status });
    status
}

/// Cancellation handle for one active stream.
#[derive(Debug)]
pub struct StreamHandle {
    /// Profile the stream belongs to.
    pub profile_id: String,
    /// Abort handle for the streaming task.
    pub abort: tokio::task::AbortHandle,
}

/// Registry of active SSE stream tasks keyed by stream id; bounded by active windows.
#[derive(Debug, Default)]
pub struct StreamRegistry {
    next_generation: AtomicU64,
    inner: Mutex<HashMap<String, (u64, StreamHandle)>>,
}

impl StreamRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a stream, rejecting duplicate ids. Returns the generation token used on finish.
    pub fn insert(
        &self,
        stream_id: &str,
        profile_id: &str,
        abort: tokio::task::AbortHandle,
    ) -> Result<u64, ApiErrorPayload> {
        let mut guard = self.inner.lock().map_err(|_| {
            ApiErrorPayload::new(
                "stream_registry_unavailable",
                "Stream registry is unavailable.",
            )
        })?;
        if guard.contains_key(stream_id) {
            return Err(ApiErrorPayload::new(
                "stream_exists",
                "A stream with this id is already open.",
            ));
        }
        let generation = self.next_generation.fetch_add(1, Ordering::Relaxed) + 1;
        guard.insert(
            stream_id.to_owned(),
            (
                generation,
                StreamHandle {
                    profile_id: profile_id.to_owned(),
                    abort,
                },
            ),
        );
        Ok(generation)
    }

    /// Removes a finished stream if the generation still matches.
    pub fn finish(&self, stream_id: &str, generation: u64) {
        if let Ok(mut guard) = self.inner.lock() {
            if guard
                .get(stream_id)
                .is_some_and(|(current, _)| *current == generation)
            {
                guard.remove(stream_id);
            }
        }
    }

    /// Cancel only the subscription acknowledged by the opening command.
    pub fn cancel(&self, stream_id: &str, profile_id: &str, generation: u64) -> bool {
        let Ok(mut guard) = self.inner.lock() else {
            return false;
        };
        if !guard.get(stream_id).is_some_and(|(active, stream)| {
            *active == generation && stream.profile_id == profile_id
        }) {
            return false;
        }
        if let Some((_, handle)) = guard.remove(stream_id) {
            handle.abort.abort();
            true
        } else {
            false
        }
    }

    /// Cancels every stream belonging to a profile (logout/profile switch).
    pub fn cancel_profile(&self, profile_id: &str) -> usize {
        let Ok(mut guard) = self.inner.lock() else {
            return 0;
        };
        let ids: Vec<String> = guard
            .iter()
            .filter(|(_, (_, handle))| handle.profile_id == profile_id)
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ids {
            if let Some((_, handle)) = guard.remove(id) {
                handle.abort.abort();
            }
        }
        ids.len()
    }

    /// Cancels all active streams (logout/revocation/shutdown).
    pub fn cancel_all(&self) -> usize {
        let Ok(mut guard) = self.inner.lock() else {
            return 0;
        };
        let count = guard.len();
        for (_, (_, handle)) in guard.drain() {
            handle.abort.abort();
        }
        count
    }

    /// Number of active streams.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.lock().map(|guard| guard.len()).unwrap_or(0)
    }

    /// Returns true when no streams are active.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Tauri command: open an authenticated SSE stream forwarding chunks to the provided channel.
///
/// `state` is the app-managed `BackendState`; the upstream request is awaited here so HTTP errors
/// (401/403/404/410) surface as typed invoke errors before the channel starts.
#[tauri::command]
pub async fn events_open<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, crate::BackendState>,
    owner: AccountScope,
    request: SseOpenRequest,
    on_event: Channel<SseStreamMessage>,
) -> Result<u64, ApiErrorPayload> {
    validate_stream_id(&request.stream_id)?;
    if request.profile_id != owner.profile_id {
        return Err(account_changed());
    }
    let (profile, credential) = state.authorize_account(&owner)?;
    let response = match open_sse(
        state.api().stream_http(),
        &profile.server_url,
        &credential,
        &request.path,
        request.last_event_id,
    )
    .await
    {
        Ok(response) => response,
        Err(error) => {
            if error.status == Some(401) {
                if !crate::handle_revocation(&app, &state, &profile, &credential) {
                    return Err(account_changed());
                }
            } else {
                drop(state.recheck_account(&owner, &credential)?);
            }
            return Err(error);
        }
    };
    let _active = state.recheck_account(&owner, &credential)?;
    let stream_id = request.stream_id.clone();
    let profile_id = profile.id.clone();
    let registry = Arc::clone(state.streams());
    let spawn_handle = tokio::spawn(async move {
        forward_sse(response, |message| on_event.send(message).is_ok()).await;
    });
    let abort = spawn_handle.abort_handle();
    let generation = match registry.insert(&stream_id, &profile_id, abort) {
        Ok(generation) => generation,
        Err(error) => {
            spawn_handle.abort();
            return Err(error);
        }
    };
    let registry_for_finish = Arc::clone(&registry);
    tokio::spawn(async move {
        let _ = spawn_handle.await;
        registry_for_finish.finish(&stream_id, generation);
    });
    Ok(generation)
}

/// Tauri command: cancel one open SSE stream.
#[tauri::command]
pub fn events_close(
    state: tauri::State<'_, crate::BackendState>,
    owner: AccountScope,
    stream_id: String,
    generation: u64,
) -> Result<bool, ApiErrorPayload> {
    state.with_account(&owner, || {
        state
            .streams()
            .cancel(&stream_id, &owner.profile_id, generation)
    })
}

/// Tauri command: close the current owner's subscriptions. Logout and switching
/// profiles also cancel them natively, before publishing the identity change.
#[tauri::command]
pub fn events_close_all(
    state: tauri::State<'_, crate::BackendState>,
    owner: AccountScope,
) -> Result<usize, ApiErrorPayload> {
    state.with_account(&owner, || state.streams().cancel_profile(&owner.profile_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    #[derive(Debug, Clone)]
    struct CapturedHead {
        text: String,
    }

    fn spawn_sse_server(
        status: &'static str,
        body_chunks: Vec<(&'static str, u64)>,
    ) -> (String, Arc<Mutex<Option<CapturedHead>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind sse server");
        let addr = listener.local_addr().expect("local addr");
        let captured = Arc::new(Mutex::new(None));
        let captured_clone = Arc::clone(&captured);
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 2048];
                loop {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => {
                            buffer.extend_from_slice(&chunk[..read]);
                            if buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                if let Ok(mut guard) = captured_clone.lock() {
                    *guard = Some(CapturedHead {
                        text: String::from_utf8_lossy(&buffer).into_owned(),
                    });
                }
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: text/event-stream; charset=utf-8\r\ncache-control: no-cache\r\nconnection: close\r\n\r\n"
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.flush();
                for (body, delay_ms) in body_chunks {
                    if delay_ms > 0 {
                        thread::sleep(Duration::from_millis(delay_ms));
                    }
                    let _ = stream.write_all(body.as_bytes());
                    let _ = stream.flush();
                }
            }
        });
        (format!("http://{addr}"), captured)
    }

    #[test]
    fn stream_ids_and_paths_are_validated() {
        assert!(validate_stream_id("project:abc-123").is_ok());
        for bad in [
            "",
            "has space",
            "semi;colon",
            "slash/path",
            &"a".repeat(200),
        ] {
            assert!(validate_stream_id(bad).is_err());
        }
        let base = "https://atrium.example.test";
        assert_eq!(
            resolve_sse_url(base, "/api/v1/projects/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00/events")
                .unwrap()
                .as_str(),
            "https://atrium.example.test/api/v1/projects/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00/events"
        );
        assert!(resolve_sse_url(base, "/api/v1/events").is_ok());
        assert!(resolve_sse_url(base, "/api/v1/me/events").is_ok());
        for bad in [
            "/api/v1/projects",
            "/api/v1/projects/abc/events?token=atr_pat_x",
            "/health/live",
            "/api/v1/worker/events",
            "https://evil.example/events",
        ] {
            assert!(
                resolve_sse_url(base, bad).is_err(),
                "expected {bad:?} to fail"
            );
        }
    }

    #[tokio::test]
    async fn sse_proxy_forwards_chunks_and_auth_headers_without_url_secrets() {
        let (base, captured) = spawn_sse_server(
            "200 OK",
            vec![
                ("id: 10\nevent: task.updated\ndata: {\"seq\":10}\n\n", 0),
                ("id: 11\ndata: {\"seq\":11}\n\n", 10),
            ],
        );
        let client = crate::api::ApiClient::new();
        let credential = StoredCredential::Pat {
            token: "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz".to_owned(),
        };
        let response = open_sse(
            client.stream_http(),
            &base,
            &credential,
            "/api/v1/events",
            Some(7),
        )
        .await
        .unwrap();
        let mut messages = Vec::new();
        forward_sse(response, |message| {
            messages.push(message);
            true
        })
        .await;
        assert!(matches!(
            messages.first(),
            Some(SseStreamMessage::Opened { status: 200 })
        ));
        let combined: String = messages
            .iter()
            .filter_map(|message| match message {
                SseStreamMessage::Chunk { data } => Some(data.as_str()),
                _ => None,
            })
            .collect();
        assert!(combined.contains("id: 10"));
        assert!(combined.contains("id: 11"));
        assert!(matches!(
            messages.last(),
            Some(SseStreamMessage::Closed { status: 200 })
        ));

        let head = captured
            .lock()
            .unwrap()
            .clone()
            .expect("captured request")
            .text;
        let lower = head.to_ascii_lowercase();
        let request_line = head.lines().next().unwrap_or_default();
        assert!(lower.starts_with("get /api/v1/events "));
        assert!(lower.contains("authorization: bearer atr_pat_test_"));
        assert!(lower.contains("last-event-id: 7"));
        assert!(lower.contains("accept: text/event-stream"));
        assert!(!request_line.contains("token"));
        assert!(!request_line.contains("atr_pat_"));
        assert!(!request_line.contains("?last_event_id"));
    }

    #[tokio::test]
    async fn sse_keeps_czech_labels_and_unicode_split_between_http_chunks() {
        let frame = "id: 42\ndata: {\"title\":\"Příliš žluťoučký 🚀\"}\n\n";
        let chunks = frame.bytes().map(|b| Ok::<_, std::io::Error>(vec![b]));
        let body = reqwest::Body::wrap_stream(futures_util::stream::iter(chunks));
        let response = reqwest::Response::from(tauri::http::Response::new(body));
        let mut forwarded = String::new();
        forward_sse(response, |message| {
            if let SseStreamMessage::Chunk { data } = message {
                forwarded.push_str(&data);
            }
            true
        })
        .await;
        assert_eq!(forwarded, frame);
    }

    #[tokio::test]
    async fn sse_proxy_maps_upstream_errors_typed() {
        let (base, _captured) = spawn_sse_server(
            "401 Unauthorized",
            vec![(
                "{\"error\":{\"code\":\"invalid_token\",\"message\":\"Token is invalid.\",\"retryable\":false}}",
                0,
            )],
        );
        let client = crate::api::ApiClient::new();
        let credential = StoredCredential::Pat {
            token: "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz".to_owned(),
        };
        let error = open_sse(
            client.stream_http(),
            &base,
            &credential,
            "/api/v1/events",
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(error.status, Some(401));
        assert_eq!(error.code, "invalid_token");
    }

    #[test]
    fn stream_registry_cancels_by_id_profile_and_all() {
        let registry = StreamRegistry::new();
        assert!(registry.is_empty());
        // Test the registry bookkeeping with lightweight sleeping tasks.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let mut handles = Vec::new();
        for _ in 0..3 {
            handles.push(runtime.spawn(async {
                tokio::time::sleep(Duration::from_secs(60)).await;
            }));
        }
        let gen_a = registry
            .insert("project:a", "profile-1", handles[0].abort_handle())
            .unwrap();
        assert!(registry
            .insert("project:a", "profile-1", handles[1].abort_handle())
            .is_err());
        registry
            .insert("account:b", "profile-1", handles[1].abort_handle())
            .unwrap();
        registry
            .insert("project:c", "profile-2", handles[2].abort_handle())
            .unwrap();
        assert_eq!(registry.len(), 3);
        assert_eq!(registry.cancel_profile("profile-1"), 2);
        assert_eq!(registry.len(), 1);
        registry.finish("project:a", gen_a);
        assert!(!registry.cancel("project:a", "profile-1", gen_a));
        assert_eq!(registry.cancel_profile("profile-2"), 1);
        assert!(registry.is_empty());
        runtime.block_on(async {
            tokio::time::sleep(Duration::from_millis(5)).await;
        });
        for handle in handles {
            handle.abort();
        }
    }
}

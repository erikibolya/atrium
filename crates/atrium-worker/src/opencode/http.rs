//! Minimal bounded HTTP/1.1 client for the local `OpenCode` server.
//!
//! The built-in transport intentionally speaks plain HTTP/1.1 over a Tokio `TcpStream` to the
//! loopback `OpenCode` runtime: no extra TLS stack, redirects, proxies or connection reuse. It
//! supports `Content-Length`, `Transfer-Encoding: chunked` and close-delimited responses, which
//! covers JSON control calls and streaming SSE `EventSource` responses needed by the adapter.
//! Request headers (including `Authorization`) are never logged or included in errors.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::future::Future;
use std::io;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

use crate::exec::CancelToken;

use super::config::BaseUrl;

/// Maximum bytes accepted for one HTTP header line.
const MAX_HEADER_LINE_BYTES: usize = 16 * 1024;
/// Maximum bytes accepted for one chunk-size/trailer line.
const MAX_CHUNK_LINE_BYTES: usize = 4 * 1024;
/// Size of each body read chunk.
const READ_CHUNK_BYTES: usize = 8192;

/// Internal transport error; mapped to `OpenCodeError` with operation + redaction by the client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HttpError {
    /// TCP connect failed or timed out.
    Connect(String),
    /// Socket write/read failed.
    Io(String),
    /// Connect/read/write timeout.
    Timeout,
    /// Caller cancellation token fired.
    Cancelled,
    /// Malformed or unsupported HTTP response.
    Protocol(String),
    /// Response exceeded the configured byte cap.
    ResponseTooLarge(usize),
}

/// One HTTP request description.
pub(crate) struct HttpRequest<'a> {
    pub(crate) method: &'a str,
    pub(crate) path: &'a str,
    pub(crate) accept: &'a str,
    pub(crate) content_type: Option<&'a str>,
    pub(crate) body: Option<&'a [u8]>,
}

/// Timeout/budget settings for one request.
#[derive(Debug, Clone)]
pub(crate) struct HttpTimeouts {
    pub(crate) connect_timeout: Duration,
    pub(crate) io_timeout: Duration,
    pub(crate) max_header_bytes: usize,
}

/// Outcome of one request after headers have been parsed.
pub(crate) struct HttpResponse {
    pub(crate) status: u16,
    pub(crate) reader: BufReader<TcpStream>,
    framing: Framing,
}

impl HttpResponse {
    /// Reads the complete response body up to `max_response_bytes` using `io_timeout` per read.
    pub(crate) async fn read_body(
        self,
        max_response_bytes: usize,
        io_timeout: Duration,
        cancel: &CancelToken,
    ) -> Result<Vec<u8>, HttpError> {
        let mut stream = HttpStream {
            reader: self.reader,
            framing: self.framing,
            done: false,
        };
        let mut body = Vec::new();
        while let Some(chunk) = stream
            .next_chunk_with_timeout(READ_CHUNK_BYTES, io_timeout, cancel)
            .await?
        {
            if body.len().saturating_add(chunk.len()) > max_response_bytes {
                return Err(HttpError::ResponseTooLarge(max_response_bytes));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }

    /// Converts the response into a streaming body reader (used for SSE).
    pub(crate) fn into_stream(self) -> HttpStream {
        HttpStream {
            reader: self.reader,
            framing: self.framing,
            done: false,
        }
    }
}

/// Streaming response body reader with per-read timeout and cancellation.
pub(crate) struct HttpStream {
    reader: BufReader<TcpStream>,
    framing: Framing,
    done: bool,
}

impl HttpStream {
    /// Reads the next body chunk (never larger than `max_chunk`), or `None` at end of body.
    ///
    /// `timeout` bounds each individual socket/metadata read; cancellation is checked promptly.
    #[allow(clippy::too_many_lines)]
    pub(crate) async fn next_chunk_with_timeout(
        &mut self,
        max_chunk: usize,
        timeout: Duration,
        cancel: &CancelToken,
    ) -> Result<Option<Vec<u8>>, HttpError> {
        if self.done || max_chunk == 0 {
            return Ok(None);
        }
        loop {
            match &mut self.framing {
                Framing::ContentLength { remaining } => {
                    if *remaining == 0 {
                        self.done = true;
                        return Ok(None);
                    }
                    let want =
                        usize::try_from((*remaining).min(max_chunk as u64)).unwrap_or(max_chunk);
                    let mut buffer = vec![0u8; want];
                    let read =
                        with_io_limits(self.reader.read(&mut buffer), timeout, cancel).await?;
                    if read == 0 {
                        return Err(HttpError::Io(
                            "connection closed before content-length was satisfied".to_owned(),
                        ));
                    }
                    *remaining -= u64::try_from(read).unwrap_or(u64::MAX);
                    buffer.truncate(read);
                    if *remaining == 0 {
                        self.done = true;
                    }
                    return Ok(Some(buffer));
                }
                Framing::Close => {
                    let mut buffer = vec![0u8; max_chunk];
                    let read =
                        with_io_limits(self.reader.read(&mut buffer), timeout, cancel).await?;
                    if read == 0 {
                        self.done = true;
                        return Ok(None);
                    }
                    buffer.truncate(read);
                    return Ok(Some(buffer));
                }
                Framing::Chunked(state) => match *state {
                    ChunkState::Done => {
                        self.done = true;
                        return Ok(None);
                    }
                    ChunkState::NeedSize => {
                        let line = read_line_bounded_with_timeout(
                            &mut self.reader,
                            MAX_CHUNK_LINE_BYTES,
                            timeout,
                            cancel,
                        )
                        .await?;
                        let text = String::from_utf8_lossy(&line);
                        let size_text = text.trim().split(';').next().unwrap_or("").trim();
                        if size_text.is_empty() {
                            return Err(HttpError::Protocol(
                                "chunked response had an empty chunk size".to_owned(),
                            ));
                        }
                        let size = u64::from_str_radix(size_text, 16).map_err(|_| {
                            HttpError::Protocol(
                                "chunked response had an invalid chunk size".to_owned(),
                            )
                        })?;
                        *state = if size == 0 {
                            ChunkState::Trailers
                        } else {
                            ChunkState::Data { remaining: size }
                        };
                    }
                    ChunkState::Data { remaining } => {
                        if remaining == 0 {
                            *state = ChunkState::DataCrlf;
                            continue;
                        }
                        let want =
                            usize::try_from(remaining.min(max_chunk as u64)).unwrap_or(max_chunk);
                        let mut buffer = vec![0u8; want];
                        let read =
                            with_io_limits(self.reader.read(&mut buffer), timeout, cancel).await?;
                        if read == 0 {
                            return Err(HttpError::Io(
                                "connection closed inside a chunked body".to_owned(),
                            ));
                        }
                        let remaining =
                            remaining.saturating_sub(u64::try_from(read).unwrap_or(u64::MAX));
                        buffer.truncate(read);
                        if remaining == 0 {
                            *state = ChunkState::DataCrlf;
                        } else {
                            *state = ChunkState::Data { remaining };
                        }
                        return Ok(Some(buffer));
                    }
                    ChunkState::DataCrlf => {
                        let line = read_line_bounded_with_timeout(
                            &mut self.reader,
                            MAX_CHUNK_LINE_BYTES,
                            timeout,
                            cancel,
                        )
                        .await?;
                        if !line.is_empty() && line != b"\r\n" && line != b"\n" {
                            return Err(HttpError::Protocol(
                                "chunked response had a malformed chunk terminator".to_owned(),
                            ));
                        }
                        *state = ChunkState::NeedSize;
                    }
                    ChunkState::Trailers => {
                        let line = read_line_bounded_with_timeout(
                            &mut self.reader,
                            MAX_CHUNK_LINE_BYTES,
                            timeout,
                            cancel,
                        )
                        .await?;
                        if line.is_empty() || line == b"\r\n" || line == b"\n" {
                            *state = ChunkState::Done;
                        }
                    }
                },
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Framing {
    ContentLength { remaining: u64 },
    Chunked(ChunkState),
    Close,
}

#[derive(Debug, Clone, Copy)]
enum ChunkState {
    NeedSize,
    Data { remaining: u64 },
    DataCrlf,
    Trailers,
    Done,
}

/// Sends an HTTP/1.1 request and parses the response head.
///
/// The TCP stream is closed after the response body is consumed/abandoned (`Connection: close`).
pub(crate) async fn send(
    base: &BaseUrl,
    auth_header: Option<&str>,
    request: &HttpRequest<'_>,
    timeouts: &HttpTimeouts,
    cancel: &CancelToken,
) -> Result<HttpResponse, HttpError> {
    if cancel.is_cancelled() {
        return Err(HttpError::Cancelled);
    }
    validate_request(request)?;
    let mut stream = connect(base, timeouts.connect_timeout, cancel).await?;
    let mut head = String::new();
    let target = base.target(request.path);
    if target.contains('\r') || target.contains('\n') || target.contains('\0') {
        return Err(HttpError::Protocol("invalid request target".to_owned()));
    }
    let _ = write!(head, "{} {target} HTTP/1.1\r\n", request.method);
    let _ = write!(head, "Host: {}\r\n", base.host_header());
    let _ = write!(head, "Accept: {}\r\n", request.accept);
    let _ = write!(head, "Connection: close\r\n");
    if let Some(content_type) = request.content_type {
        let _ = write!(head, "Content-Type: {content_type}\r\n");
    }
    if let Some(body) = request.body {
        let _ = write!(head, "Content-Length: {}\r\n", body.len());
    }
    if let Some(auth) = auth_header {
        let _ = write!(head, "Authorization: {auth}\r\n");
    }
    head.push_str("\r\n");

    with_io_limits(
        stream.write_all(head.as_bytes()),
        timeouts.io_timeout,
        cancel,
    )
    .await?;
    if let Some(body) = request.body {
        with_io_limits(stream.write_all(body), timeouts.io_timeout, cancel).await?;
    }
    with_io_limits(stream.flush(), timeouts.io_timeout, cancel).await?;

    let mut reader = BufReader::new(stream);
    let mut header_bytes = 0usize;
    loop {
        let status_line = read_line_bounded_with_timeout(
            &mut reader,
            MAX_HEADER_LINE_BYTES,
            timeouts.io_timeout,
            cancel,
        )
        .await?;
        header_bytes = header_bytes.saturating_add(status_line.len());
        if header_bytes > timeouts.max_header_bytes {
            return Err(HttpError::Protocol("HTTP headers exceeded cap".to_owned()));
        }
        if status_line.is_empty() {
            return Err(HttpError::Io(
                "connection closed before HTTP status line".to_owned(),
            ));
        }
        let status_text = String::from_utf8_lossy(&status_line);
        let status = parse_status_line(status_text.trim())?;
        let mut headers = HashMap::new();
        loop {
            let line = read_line_bounded_with_timeout(
                &mut reader,
                MAX_HEADER_LINE_BYTES,
                timeouts.io_timeout,
                cancel,
            )
            .await?;
            header_bytes = header_bytes.saturating_add(line.len());
            if header_bytes > timeouts.max_header_bytes {
                return Err(HttpError::Protocol("HTTP headers exceeded cap".to_owned()));
            }
            if line.is_empty() {
                return Err(HttpError::Io(
                    "connection closed before HTTP headers completed".to_owned(),
                ));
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
        let framing = response_framing(request.method, status, &headers)?;
        return Ok(HttpResponse {
            status,
            reader,
            framing,
        });
    }
}

fn validate_request(request: &HttpRequest<'_>) -> Result<(), HttpError> {
    if !matches!(request.method, "GET" | "POST") {
        return Err(HttpError::Protocol("unsupported HTTP method".to_owned()));
    }
    if request.path.contains('\r') || request.path.contains('\n') || request.path.contains('\0') {
        return Err(HttpError::Protocol("invalid request path".to_owned()));
    }
    if request.accept.contains('\r') || request.accept.contains('\n') {
        return Err(HttpError::Protocol("invalid Accept header".to_owned()));
    }
    Ok(())
}

async fn connect(
    base: &BaseUrl,
    timeout: Duration,
    cancel: &CancelToken,
) -> Result<TcpStream, HttpError> {
    let host = base.host.clone();
    let port = base.port;
    let connect = TcpStream::connect((host.as_str(), port));
    tokio::select! {
        biased;
        () = wait_cancelled(cancel) => Err(HttpError::Cancelled),
        result = tokio::time::timeout(timeout, connect) => {
            match result {
                Ok(Ok(stream)) => {
                    let _ = stream.set_nodelay(true);
                    Ok(stream)
                }
                Ok(Err(error)) => Err(HttpError::Connect(format!(
                    "could not reach OpenCode at {}:{}: {error}",
                    base.host, base.port
                ))),
                Err(_) => Err(HttpError::Connect(format!(
                    "connection to OpenCode at {}:{} timed out",
                    base.host, base.port
                ))),
            }
        }
    }
}

fn parse_status_line(line: &str) -> Result<u16, HttpError> {
    let mut parts = line.split_whitespace();
    let version = parts
        .next()
        .ok_or_else(|| HttpError::Protocol("missing HTTP version".to_owned()))?;
    if !version.starts_with("HTTP/1.") {
        return Err(HttpError::Protocol("unsupported HTTP version".to_owned()));
    }
    let status = parts
        .next()
        .ok_or_else(|| HttpError::Protocol("missing HTTP status".to_owned()))?
        .parse::<u16>()
        .map_err(|_| HttpError::Protocol("invalid HTTP status code".to_owned()))?;
    Ok(status)
}

fn response_framing(
    method: &str,
    status: u16,
    headers: &HashMap<String, String>,
) -> Result<Framing, HttpError> {
    if method == "HEAD" || status == 204 || status == 304 {
        return Ok(Framing::ContentLength { remaining: 0 });
    }
    if let Some(transfer) = headers.get("transfer-encoding")
        && transfer
            .split(',')
            .any(|part| part.trim().eq_ignore_ascii_case("chunked"))
    {
        return Ok(Framing::Chunked(ChunkState::NeedSize));
    }
    if let Some(length) = headers.get("content-length") {
        let length = length
            .trim()
            .parse::<u64>()
            .map_err(|_| HttpError::Protocol("invalid Content-Length header".to_owned()))?;
        return Ok(Framing::ContentLength { remaining: length });
    }
    Ok(Framing::Close)
}

async fn read_line_bounded_with_timeout<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    max_line_bytes: usize,
    timeout: Duration,
    cancel: &CancelToken,
) -> Result<Vec<u8>, HttpError> {
    let mut out = Vec::new();
    loop {
        if cancel.is_cancelled() {
            return Err(HttpError::Cancelled);
        }
        let available = tokio::select! {
            biased;
            () = wait_cancelled(cancel) => return Err(HttpError::Cancelled),
            result = tokio::time::timeout(timeout, reader.fill_buf()) => {
                match result {
                    Ok(Ok(bytes)) => bytes,
                    Ok(Err(error)) => return Err(HttpError::Io(error.to_string())),
                    Err(_) => return Err(HttpError::Timeout),
                }
            }
        };
        if available.is_empty() {
            return Ok(out);
        }
        let newline = available.iter().position(|&byte| byte == b'\n');
        let take = newline.map_or(available.len(), |position| position + 1);
        if out.len().saturating_add(take) > max_line_bytes {
            return Err(HttpError::Protocol("HTTP line exceeded cap".to_owned()));
        }
        out.extend_from_slice(&available[..take]);
        reader.consume(take);
        if newline.is_some() {
            return Ok(out);
        }
    }
}

async fn with_io_limits<F, T>(
    future: F,
    timeout: Duration,
    cancel: &CancelToken,
) -> Result<T, HttpError>
where
    F: Future<Output = io::Result<T>>,
{
    tokio::select! {
        biased;
        () = wait_cancelled(cancel) => Err(HttpError::Cancelled),
        result = tokio::time::timeout(timeout, future) => {
            match result {
                Ok(Ok(value)) => Ok(value),
                Ok(Err(error)) => Err(HttpError::Io(error.to_string())),
                Err(_) => Err(HttpError::Timeout),
            }
        }
    }
}

async fn wait_cancelled(cancel: &CancelToken) {
    if cancel.is_cancelled() {
        return;
    }
    loop {
        tokio::time::sleep(Duration::from_millis(10)).await;
        if cancel.is_cancelled() {
            return;
        }
    }
}

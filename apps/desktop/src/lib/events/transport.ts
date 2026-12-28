/**
 * SSE transports.
 *
 * Production uses the Tauri bridge: Rust opens the authenticated stream with the keyring
 * credential and forwards raw chunks over an IPC channel (WebView never holds a token and CSP
 * `connect-src` stays tight). The fetch transport exists for fake-server integration tests and
 * browser preview only; it accepts an injectable header provider so tests can verify request shape
 * without ever putting credentials in URLs.
 */

import { AtriumApiError, parseErrorEnvelope, toAtriumApiError } from "../api/errors";
import type { AccountScope, NativeBridge, SseOpenRequest } from "../runtime/types";

export interface SseTransportRequest {
  streamId: string;
  profileId: string;
  path: string;
  lastEventId?: number | null;
}

export interface SseTransportHandlers {
  onChunk(data: string): void;
  onClosed(status?: number | null): void;
}

export interface SseTransport {
  /**
   * Opens a stream. Resolves once the response headers are accepted (HTTP 2xx) and returns a
   * close function; rejects with `AtriumApiError` for initial HTTP/connection failures.
   */
  open(request: SseTransportRequest, handlers: SseTransportHandlers): Promise<() => void>;
}

/** Tauri bridge transport: Rust proxy owns credentials and forwards raw SSE text chunks. */
export function createBridgeSseTransport(
  bridge: Pick<NativeBridge, "eventsOpen">,
  owner: AccountScope,
): SseTransport {
  return {
    async open(request, handlers) {
      const openRequest: SseOpenRequest = {
        stream_id: request.streamId,
        profile_id: request.profileId,
        path: request.path,
        last_event_id: request.lastEventId ?? null,
      };
      try {
        const close = await bridge.eventsOpen(openRequest, (message) => {
          if (message.kind === "chunk") {
            handlers.onChunk(message.data);
          } else if (message.kind === "closed") {
            handlers.onClosed(message.status);
          } else if (message.kind === "error") {
            // Mid-stream error: end the stream so the client reconnects with backoff.
            handlers.onClosed(message.error.status ?? null);
          }
        }, owner);
        return () => {
          try {
            close();
          } catch {
            // ignore close errors
          }
        };
      } catch (error) {
        throw toAtriumApiError(error);
      }
    },
  };
}

export interface FetchSseTransportOptions {
  baseUrl: string;
  fetchImpl?: typeof fetch;
  /** Extra request headers (tests only; production never calls this transport). */
  headers?: () => Record<string, string> | Promise<Record<string, string>>;
  /** Also send Last-Event-ID as query fallback for EventSource-compatible servers. */
  queryCursor?: boolean;
}

/**
 * Streaming fetch transport for browser/test use. Tokens must never be placed in the URL;
 * callers may only add them as Authorization headers in tests/fake servers.
 */
export function createFetchSseTransport(options: FetchSseTransportOptions): SseTransport {
  const fetchImpl = options.fetchImpl ?? fetch;
  return {
    async open(request, handlers) {
      const base = options.baseUrl.replace(/\/+$/, "");
      if (!request.path.startsWith("/") || request.path.includes("\\")) {
        throw new AtriumApiError({
          code: "invalid_path",
          message: "SSE path is invalid.",
          status: null,
          retryable: false,
        });
      }
      let url = `${base}${request.path}`;
      if (options.queryCursor && request.lastEventId !== undefined && request.lastEventId !== null) {
        const separator = url.includes("?") ? "&" : "?";
        url += `${separator}last_event_id=${encodeURIComponent(String(request.lastEventId))}`;
      }
      const extraHeaders = options.headers ? await options.headers() : {};
      const headers: Record<string, string> = {
        Accept: "text/event-stream",
        "Cache-Control": "no-cache",
        ...extraHeaders,
      };
      if (request.lastEventId !== undefined && request.lastEventId !== null) {
        headers["Last-Event-ID"] = String(request.lastEventId);
      }
      const controller = new AbortController();
      let response: Response;
      try {
        response = await fetchImpl(url, {
          method: "GET",
          headers,
          signal: controller.signal,
          cache: "no-store",
        });
      } catch (error) {
        if (controller.signal.aborted) {
          return () => undefined;
        }
        throw new AtriumApiError({
          code: "network_error",
          message: "Could not connect to the event stream.",
          status: null,
          retryable: true,
        });
      }
      if (!response.ok) {
        let body = "";
        try {
          body = await response.text();
        } catch {
          body = "";
        }
        const requestId = response.headers.get("x-request-id");
        const payload = parseErrorEnvelope(body, response.status, requestId);
        const retryAfter = response.headers.get("retry-after");
        if (retryAfter && /^\d+$/.test(retryAfter.trim())) {
          payload.retryable = true;
          payload.status = response.status;
        }
        throw new AtriumApiError(payload);
      }
      const body = response.body;
      if (!body) {
        throw new AtriumApiError({
          code: "invalid_server_response",
          message: "The event stream returned no body.",
          status: response.status,
          retryable: false,
        });
      }
      const reader = body.getReader();
      const decoder = new TextDecoder("utf-8");
      let closed = false;
      let finished = false;
      const finish = (status: number | null) => {
        if (finished) return;
        finished = true;
        if (!closed) handlers.onClosed(status);
      };
      void (async () => {
        try {
          while (!closed) {
            const { done, value } = await reader.read();
            if (done) break;
            if (value && value.byteLength > 0) {
              handlers.onChunk(decoder.decode(value, { stream: true }));
            }
          }
          const tail = decoder.decode();
          if (tail && !closed) handlers.onChunk(tail);
          finish(response.status);
        } catch {
          if (!closed) finish(null);
        }
      })();
      return () => {
        closed = true;
        controller.abort();
        void reader.cancel().catch(() => undefined);
      };
    },
  };
}

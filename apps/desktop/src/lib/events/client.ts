/**
 * Realtime stream client implementing CONTRACTS §4 recovery semantics:
 *
 * snapshot fetch -> store `as_of_seq` -> open SSE with `Last-Event-ID` -> drop `seq <= as_of_seq`
 * -> apply events in order. Handles `stream.reset`, seq gaps, out-of-order/duplicate delivery,
 * 409/410 cursor errors, reconnect backoff with jitter, unknown event types/fields and
 * revocation (401/403 closes the stream, invokes `onRevoked`, never reconnects).
 */

import { AtriumApiError, toAtriumApiError } from "../api/errors";
import { clampServerRetry, computeReconnectDelay } from "./backoff";
import { SseParser } from "./parser";
import type { SseTransport } from "./transport";
import {
  isKnownEventType,
  isStreamResetEvent,
  normalizeEventEnvelope,
  streamResetPayload,
  type EventEnvelope,
} from "./types";

export type ConnectionState =
  | "idle"
  | "connecting"
  | "live"
  | "reconnecting"
  | "offline"
  | "revoked"
  | "error"
  | "closed";

export interface SnapshotResult<T> {
  snapshot: T;
  /** Authoritative stream cursor when known; `null`/0 means "start at the server head". */
  asOfSeq: number | null;
}

function normalizeCursor(asOfSeq: number | null | undefined): number | null {
  return typeof asOfSeq === "number" && Number.isFinite(asOfSeq) && asOfSeq > 0
    ? asOfSeq
    : null;
}

export interface SnapshotSource<T> {
  fetch(): Promise<SnapshotResult<T>>;
  apply(snapshot: T, asOfSeq: number): void;
}

export interface RealtimeClientOptions<T> {
  streamKey: string;
  profileId: string;
  path: string;
  /** Optional fallback path used once when the primary path returns 404 (e.g. `/me/events`). */
  fallbackPath?: string;
  streamId?: string;
  transport: SseTransport;
  snapshot: SnapshotSource<T>;
  onEvent?: (event: EventEnvelope) => void;
  onReset?: (reason: string) => void;
  onStateChange?: (state: ConnectionState) => void;
  onRevoked?: (error: AtriumApiError) => void;
  onUnknownEvent?: (event: EventEnvelope) => void;
  onError?: (error: AtriumApiError) => void;
  setTimeout?: (callback: () => void, ms: number) => ReturnType<typeof setTimeout>;
  clearTimeout?: (handle: ReturnType<typeof setTimeout>) => void;
  random?: () => number;
  baseBackoffMs?: number;
  maxBackoffMs?: number;
  maxSeenIds?: number;
  maxBufferedEvents?: number;
}

let streamCounter = 0;

function randomStreamSuffix(): string {
  try {
    if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
      return crypto.randomUUID().replace(/[^A-Za-z0-9_-]/g, "");
    }
  } catch {
    // Fall through to timestamp/random suffix when Web Crypto is unavailable.
  }
  return `${Date.now().toString(36)}-${Math.floor(Math.random() * 0xffffffff).toString(36)}`;
}

export function makeStreamId(prefix: string): string {
  streamCounter += 1;
  const safe = prefix.replace(/[^A-Za-z0-9:_-]/g, "_").slice(0, 72);
  // Unique across WebView reloads/windows: the Rust proxy keeps old streams registered until
  // their channels fail, so a reload must not reuse the same id (`stream_exists`) and wedge the
  // new page in a reconnect loop forever.
  return `${safe}:${streamCounter}:${randomStreamSuffix()}`;
}

export class RealtimeStreamClient<T> {
  private readonly options: RealtimeClientOptions<T>;
  private readonly streamId: string;
  private readonly seenIds = new Set<string>();
  private readonly maxSeenIds: number;
  private state: ConnectionState = "idle";
  private stopped = false;
  private recovering = false;
  private recoveryInFlight = false;
  private lastSeq: number | null = null;
  private closeStream: (() => void) | null = null;
  private streamGeneration = 0;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private attempt = 0;
  private serverRetryMs: number | undefined;
  private currentPath: string;
  private usedFallback = false;
  private pendingLive: EventEnvelope[] = [];
  private readonly maxBufferedEvents: number;
  private readonly setTimer: NonNullable<RealtimeClientOptions<T>["setTimeout"]>;
  private readonly clearTimer: NonNullable<RealtimeClientOptions<T>["clearTimeout"]>;
  private readonly random: () => number;

  constructor(options: RealtimeClientOptions<T>) {
    this.options = options;
    this.streamId =
      options.streamId ?? makeStreamId(`sse:${options.streamKey}:${options.profileId}`);
    this.maxSeenIds = options.maxSeenIds ?? 2048;
    this.maxBufferedEvents = options.maxBufferedEvents ?? 500;
    this.currentPath = options.path;
    this.setTimer = options.setTimeout ?? ((callback, ms) => globalThis.setTimeout(callback, ms));
    this.clearTimer = options.clearTimeout ?? ((handle) => globalThis.clearTimeout(handle));
    this.random = options.random ?? Math.random;
  }

  getState(): ConnectionState {
    return this.state;
  }

  getLastEventId(): number | null {
    return this.lastSeq;
  }

  getStreamId(): string {
    return this.streamId;
  }

  /** Starts the stream: snapshot first, then opens SSE from `as_of_seq`. */
  start(): void {
    if (this.stopped) return;
    if (this.state === "connecting" || this.state === "live" || this.state === "reconnecting") {
      return;
    }
    void this.initialSnapshotAndOpen();
  }

  /** Stops the stream and clears timers; safe to call multiple times. */
  stop(): void {
    this.stopped = true;
    this.recovering = false;
    this.recoveryInFlight = false;
    this.clearReconnectTimer();
    this.closeActiveStream();
    this.pendingLive = [];
    this.setState("closed");
  }

  /** Forces an authoritative snapshot refetch and stream resume (manual resync). */
  resync(reason = "manual_resync"): void {
    if (this.stopped) return;
    this.beginRecovery(reason);
  }

  private setState(next: ConnectionState): void {
    if (this.state === next) return;
    this.state = next;
    this.options.onStateChange?.(next);
  }

  private effectiveOffline(): boolean {
    return typeof navigator !== "undefined" && navigator.onLine === false;
  }

  private clearReconnectTimer(): void {
    if (this.reconnectTimer !== null) {
      this.clearTimer(this.reconnectTimer);
      this.reconnectTimer = null;
    }
  }

  private closeActiveStream(): void {
    this.streamGeneration += 1;
    const close = this.closeStream;
    this.closeStream = null;
    if (close) {
      try {
        close();
      } catch {
        // ignore close failures
      }
    }
  }

  private recordSeen(id: string): boolean {
    if (this.seenIds.has(id)) return false;
    this.seenIds.add(id);
    if (this.seenIds.size > this.maxSeenIds) {
      const first = this.seenIds.values().next().value;
      if (first !== undefined) this.seenIds.delete(first);
    }
    return true;
  }

  private async initialSnapshotAndOpen(): Promise<void> {
    this.setState("connecting");
    try {
      const result = await this.options.snapshot.fetch();
      if (this.stopped) return;
      const cursor = normalizeCursor(result.asOfSeq);
      this.options.snapshot.apply(result.snapshot, cursor ?? 0);
      // No snapshot cursor (for example account notifications expose no stream seq) must mean
      // "open at the server's current head" (no Last-Event-ID). Sending Last-Event-ID: 0 instead
      // replays every historic event; any filtered/deleted sequence gap then causes an endless
      // recovery loop that flickers Live -> Reconnecting.
      this.lastSeq = cursor;
      await this.openStream();
    } catch (error) {
      if (this.stopped) return;
      const typed = toAtriumApiError(error);
      if (this.handleAuthFailure(typed)) return;
      this.options.onError?.(typed);
      this.scheduleReconnect();
    }
  }

  private async openStream(): Promise<void> {
    if (this.stopped) return;
    if (this.closeStream) {
      // Never allow two simultaneous transports for one stream.
      this.closeActiveStream();
    }
    const generation = ++this.streamGeneration;
    const parser = new SseParser();
    let closeFn: (() => void) | null = null;
    try {
      closeFn = await this.options.transport.open(
        {
          streamId: this.streamId,
          profileId: this.options.profileId,
          path: this.currentPath,
          lastEventId: this.lastSeq,
        },
        {
          onChunk: (data) => {
            if (this.stopped || this.streamGeneration !== generation) return;
            const retry = parser.serverRetryMs;
            const messages = parser.feed(data);
            if (retry !== undefined && retry !== this.serverRetryMs) {
              this.serverRetryMs = clampServerRetry(retry);
            }
            for (const message of messages) {
              if (message.retry !== undefined) {
                this.serverRetryMs = clampServerRetry(message.retry);
              }
              this.handleMessageData(message.data);
            }
          },
          onClosed: (status) => {
            if (this.streamGeneration !== generation) return;
            this.streamGeneration += 1;
            this.closeStream = null;
            if (this.stopped) return;
            if (status === 401 || status === 403) {
              this.handleAuthFailure(
                new AtriumApiError({
                  code: status === 401 ? "invalid_token" : "forbidden",
                  message: "Stream authorization was rejected.",
                  status,
                  retryable: false,
                }),
              );
              return;
            }
            if (this.recovering) return;
            this.scheduleReconnect();
          },
        },
      );
      if (this.stopped || this.streamGeneration !== generation) {
        closeFn();
        return;
      }
      this.closeStream = closeFn;
      this.attempt = 0;
      this.setState("live");
    } catch (error) {
      if (closeFn) closeFn();
      if (this.stopped || this.streamGeneration !== generation) return;
      const typed = toAtriumApiError(error);
      if (this.handleAuthFailure(typed)) return;
      if (
        typed.status === 404 &&
        this.options.fallbackPath &&
        !this.usedFallback &&
        this.currentPath === this.options.path
      ) {
        this.usedFallback = true;
        this.currentPath = this.options.fallbackPath;
        await this.openStream();
        return;
      }
      if (typed.status === 409 || typed.status === 410) {
        this.options.onReset?.(typed.status === 410 ? "cursor_gone" : "cursor_conflict");
        this.beginRecovery("cursor_rejected");
        return;
      }
      this.options.onError?.(typed);
      this.scheduleReconnect();
    }
  }

  private handleAuthFailure(error: AtriumApiError): boolean {
    const authStatus = error.status === 401 || error.status === 403;
    const authCode =
      ["invalid_token", "session_expired", "auth_required", "forbidden", "insufficient_scope"].includes(
        error.code,
      ) && (error.status === null || authStatus);
    if (!authStatus && !authCode) return false;
    this.stopped = true;
    this.clearReconnectTimer();
    this.closeActiveStream();
    this.pendingLive = [];
    this.setState("revoked");
    this.options.onRevoked?.(error);
    return true;
  }

  private handleMessageData(data: string): void {
    const trimmed = data.trim();
    if (!trimmed) return;
    let parsed: unknown;
    try {
      parsed = JSON.parse(trimmed);
    } catch {
      // Ignore malformed JSON frames; keep the stream alive.
      return;
    }
    const event = normalizeEventEnvelope(parsed);
    if (!event) return;
    if (this.recovering) {
      if (this.pendingLive.length < this.maxBufferedEvents) {
        this.pendingLive.push(event);
      }
      return;
    }
    this.processEvent(event);
  }

  private processEvent(event: EventEnvelope): void {
    if (isStreamResetEvent(event)) {
      this.recordSeen(event.id);
      const reset = streamResetPayload(event);
      this.options.onReset?.(reset.reason);
      this.beginRecovery(`stream_reset:${reset.reason}`);
      return;
    }
    if (this.seenIds.has(event.id)) return;
    if (this.lastSeq !== null) {
      // Server `seq` is a global sequence while streams filter by scope/project/account, so a gap
      // between consecutive delivered events is normal. Apply every strictly newer event and keep
      // the Last-Event-ID cursor monotonic; only true stream resets / 409 / 410 trigger recovery.
      if (event.seq <= this.lastSeq) return;
    }
    this.recordSeen(event.id);
    this.applyOrderedEvent(event);
  }

  private applyOrderedEvent(event: EventEnvelope): void {
    if (isStreamResetEvent(event)) {
      this.options.onReset?.("stream_reset");
      this.beginRecovery("stream_reset");
      return;
    }
    if (this.lastSeq !== null && event.seq <= this.lastSeq) return;
    this.lastSeq = event.seq;
    if (!isKnownEventType(event.type)) {
      this.options.onUnknownEvent?.(event);
      return;
    }
    this.options.onEvent?.(event);
  }

  /**
   * Snapshot recovery: keep the current stream open while fetching, buffer live events, apply the
   * authoritative snapshot, drop buffered events with `seq <= as_of_seq`, apply contiguous
   * buffered events, then reopen with `Last-Event-ID = as_of_seq`.
   */
  private beginRecovery(reason: string): void {
    if (this.stopped || this.recovering) return;
    this.recovering = true;
    this.recoveryInFlight = true;
    this.pendingLive = [];
    if (this.state !== "revoked") this.setState("reconnecting");
    void this.runRecovery(reason);
  }

  private async runRecovery(_reason: string): Promise<void> {
    try {
      const result = await this.options.snapshot.fetch();
      if (this.stopped) return;
      const cursor = normalizeCursor(result.asOfSeq);
      this.options.snapshot.apply(result.snapshot, cursor ?? 0);
      this.lastSeq = cursor;
      const buffered = cursor === null ? [] : this.pendingLive;
      this.pendingLive = [];
      this.recovering = false;
      this.recoveryInFlight = false;
      buffered.sort((a, b) => a.seq - b.seq);
      for (const event of buffered) {
        if (isStreamResetEvent(event)) {
          this.options.onReset?.("stream_reset");
          this.beginRecovery("stream_reset");
          return;
        }
        if (this.lastSeq !== null && event.seq <= this.lastSeq) continue;
        if (!this.recordSeen(event.id)) continue;
        this.applyOrderedEvent(event);
      }
      this.closeActiveStream();
      this.attempt = 0;
      if (!this.stopped) await this.openStream();
    } catch (error) {
      if (this.stopped) return;
      this.recovering = false;
      this.recoveryInFlight = false;
      this.pendingLive = [];
      const typed = toAtriumApiError(error);
      if (this.handleAuthFailure(typed)) return;
      this.options.onError?.(typed);
      this.closeActiveStream();
      this.scheduleReconnect();
    }
  }

  private scheduleReconnect(): void {
    if (this.stopped) return;
    if (this.reconnectTimer !== null) return;
    const delay = computeReconnectDelay(this.attempt, {
      baseMs: this.options.baseBackoffMs,
      maxMs: this.options.maxBackoffMs,
      random: this.random,
      serverRetryMs: this.serverRetryMs,
    });
    this.attempt += 1;
    this.setState(this.effectiveOffline() ? "offline" : "reconnecting");
    const offlineScheduled = this.state === "offline";
    this.reconnectTimer = this.setTimer(() => {
      this.reconnectTimer = null;
      if (this.stopped) return;
      if (offlineScheduled && this.effectiveOffline()) {
        this.scheduleReconnect();
        return;
      }
      void this.reconnect();
    }, delay);
  }

  private async reconnect(): Promise<void> {
    if (this.stopped) return;
    this.setState(this.effectiveOffline() ? "offline" : "reconnecting");
    if (this.lastSeq === null) {
      await this.initialSnapshotAndOpen();
      return;
    }
    await this.openStream();
  }
}

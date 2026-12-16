/**
 * Incremental SSE wire parser (docs/CONTRACTS.md §4.2).
 *
 * Handles arbitrary chunk boundaries, CRLF/LF/CR line endings, `: keepalive` comments, multi-line
 * `data:` fields, `event:`, `id:`, `retry:` and unknown fields. Bounded buffer prevents a
 * misbehaving server from growing memory without limit. No credentials are expected or parsed.
 */

export interface SseMessage {
  /** `id:` value (last event id persists per SSE semantics when supplied). */
  id?: string;
  /** `event:` name when provided. */
  event?: string;
  /** Joined multi-line `data:` payload. */
  data: string;
  /** `retry:` milliseconds when supplied in this block. */
  retry?: number;
}

export const MAX_SSE_LINE_BYTES = 1_048_576;
export const MAX_SSE_RETRY_MS = 60_000;

export class SseParser {
  private lineBuffer = "";
  private pendingCR = false;
  private sawFirstChunk = false;
  private dataLines: string[] = [];
  private eventType: string | undefined;
  private retryMs: number | undefined;
  private blockHadId = false;
  private lastEventId: string | undefined;
  private lastRetryMs: number | undefined;
  private overflowed = false;

  /** Last `id:` value seen on the stream. */
  get lastId(): string | undefined {
    return this.lastEventId;
  }

  /** Last valid `retry:` value seen on the stream. */
  get serverRetryMs(): number | undefined {
    return this.lastRetryMs;
  }

  /** Feeds a decoded text chunk and returns all messages completed in this chunk. */
  feed(chunk: string): SseMessage[] {
    const messages: SseMessage[] = [];
    if (!chunk) return messages;
    let text = chunk;
    if (!this.sawFirstChunk) {
      this.sawFirstChunk = true;
      if (text.charCodeAt(0) === 0xfeff) text = text.slice(1);
    }
    let index = 0;
    while (index < text.length) {
      const char = text[index]!;
      if (this.pendingCR) {
        this.pendingCR = false;
        if (char === "\n") {
          index += 1;
          continue;
        }
      }
      if (char === "\n" || char === "\r") {
        const line = this.lineBuffer;
        this.lineBuffer = "";
        if (char === "\r") this.pendingCR = true;
        this.processLine(line, messages);
        index += 1;
        continue;
      }
      // Accumulate line chunks up to the next line break for efficiency.
      let next = index + 1;
      while (next < text.length && text[next] !== "\n" && text[next] !== "\r") {
        next += 1;
      }
      this.lineBuffer += text.slice(index, next);
      index = next;
      if (this.lineBuffer.length > MAX_SSE_LINE_BYTES) {
        // Discard an oversized line/event defensively; never throw inside a stream loop.
        this.lineBuffer = "";
        this.overflowed = true;
        this.resetBlock();
      }
    }
    return messages;
  }

  /** Flushes a trailing unterminated line/event at EOF; call only when the stream ends. */
  end(): SseMessage[] {
    const messages: SseMessage[] = [];
    if (this.lineBuffer.length > 0) {
      const line = this.lineBuffer;
      this.lineBuffer = "";
      this.processLine(line, messages);
    }
    this.pendingCR = false;
    const dispatched = this.dispatch(messages);
    if (dispatched) messages.push(dispatched);
    this.resetBlock();
    return messages;
  }

  /** Resets all incremental state (used on reconnect with a fresh parser instance). */
  reset(): void {
    this.lineBuffer = "";
    this.pendingCR = false;
    this.sawFirstChunk = false;
    this.lastEventId = undefined;
    this.lastRetryMs = undefined;
    this.overflowed = false;
    this.resetBlock();
  }

  private resetBlock(): void {
    this.dataLines = [];
    this.eventType = undefined;
    this.retryMs = undefined;
    this.blockHadId = false;
  }

  private processLine(line: string, messages: SseMessage[]): void {
    if (line === "") {
      const message = this.dispatch(messages);
      if (message) messages.push(message);
      this.resetBlock();
      return;
    }
    if (line.startsWith(":")) return;
    const colon = line.indexOf(":");
    const field = colon === -1 ? line : line.slice(0, colon);
    let value = colon === -1 ? "" : line.slice(colon + 1);
    if (value.startsWith(" ")) value = value.slice(1);
    switch (field) {
      case "event":
        this.eventType = value;
        break;
      case "data":
        this.dataLines.push(value);
        break;
      case "id":
        if (!value.includes("\u0000")) {
          this.lastEventId = value;
          this.blockHadId = true;
        }
        break;
      case "retry":
        if (/^\d+$/.test(value)) {
          const parsed = Number.parseInt(value, 10);
          if (Number.isSafeInteger(parsed) && parsed > 0) {
            this.retryMs = Math.min(parsed, MAX_SSE_RETRY_MS);
            this.lastRetryMs = this.retryMs;
          }
        }
        break;
      default:
        // Unknown fields are ignored per SSE spec.
        break;
    }
  }

  private dispatch(_messages: SseMessage[]): SseMessage | undefined {
    if (this.dataLines.length === 0) return undefined;
    const message: SseMessage = {
      data: this.dataLines.join("\n"),
    };
    if (this.eventType !== undefined && this.eventType.length > 0) message.event = this.eventType;
    if (this.lastEventId !== undefined) message.id = this.lastEventId;
    if (this.retryMs !== undefined) message.retry = this.retryMs;
    return message;
  }
}

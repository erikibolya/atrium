/**
 * Trace JSON v1 collection and scrubbing for Atrium Capture (P5-04).
 *
 * The wire contract lives in `crates/atrium-contracts/src/capture.rs` (`TraceDocument`) and the
 * server scrubber in `crates/atrium-core/src/visual.rs::scrub_trace_value`. This module mirrors
 * the allowlist shape and applies the shared P5-03 extension redactor (`lib/redaction.ts`)
 * BEFORE local persistence, export or upload:
 *   - only `console`, `network`, `actions` fields are kept; headers, cookies, request/response
 *     bodies and arbitrary extra fields are dropped;
 *   - network URLs drop userinfo, fragments and sensitive query parameters;
 *   - console messages/targets are redacted and bounded;
 *   - `key` actions never keep target/keystroke text;
 *   - entry counts, string lengths and total bytes are capped/truncated.
 */
import {
  MAX_SUMMARY_LENGTH,
  isUuidV7,
  newUuidV7,
  stableStringify,
} from "@atrium/annotations";
import { redactSecrets } from "../lib/redaction.ts";

export const TRACE_SCHEMA_VERSION = 1 as const;
export const TRACE_MAX_ENTRIES_DEFAULT = 2_000;
export const TRACE_MAX_STRING_CHARS_DEFAULT = 4_096;
export const TRACE_MAX_BYTES_DEFAULT = 5 * 1024 * 1024;
export const TRACE_MAX_PENDING_REQUESTS = 256;

export type TraceLogLevel = "info" | "warn" | "error";
export type TraceActionKind = "click" | "key" | "navigation";

export interface TraceConsoleEntry {
  level: TraceLogLevel;
  timestamp_ms: number;
  message: string;
}

export interface TraceNetworkEntry {
  method: string;
  url: string;
  status?: number;
  duration_ms?: number;
}

export interface TraceActionEntry {
  kind: TraceActionKind;
  timestamp_ms: number;
  target?: string;
}

export interface TraceDocument {
  version: typeof TRACE_SCHEMA_VERSION;
  console: TraceConsoleEntry[];
  network: TraceNetworkEntry[];
  actions: TraceActionEntry[];
}

export interface TraceLimits {
  maxEntriesPerSection: number;
  maxStringChars: number;
  maxBytes: number;
}

export const DEFAULT_TRACE_LIMITS: Readonly<TraceLimits> = Object.freeze({
  maxEntriesPerSection: TRACE_MAX_ENTRIES_DEFAULT,
  maxStringChars: TRACE_MAX_STRING_CHARS_DEFAULT,
  maxBytes: TRACE_MAX_BYTES_DEFAULT,
});

export type TraceScrubErrorCode = "malformed_trace" | "unsupported_version" | "too_large" | "invalid_trace";

export class TraceScrubError extends Error {
  readonly code: TraceScrubErrorCode;
  constructor(code: TraceScrubErrorCode, message: string) {
    super(message);
    this.name = "TraceScrubError";
    this.code = code;
  }
}

export interface TraceSummary {
  console_count: number;
  network_count: number;
  action_count: number;
  bytes: number;
  truncated: boolean;
  redacted: true;
}

export interface ScrubbedTrace {
  document: TraceDocument;
  summary: TraceSummary;
}

export interface ScrubTraceOptions {
  limits?: Partial<TraceLimits>;
  secrets?: readonly string[];
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function effectiveLimits(options: ScrubTraceOptions = {}): TraceLimits {
  const raw = options.limits ?? {};
  const positiveInt = (value: unknown, fallback: number): number =>
    typeof value === "number" && Number.isInteger(value) && value > 0 ? value : fallback;
  return {
    maxEntriesPerSection: positiveInt(
      raw.maxEntriesPerSection,
      DEFAULT_TRACE_LIMITS.maxEntriesPerSection,
    ),
    maxStringChars: positiveInt(raw.maxStringChars, DEFAULT_TRACE_LIMITS.maxStringChars),
    maxBytes: positiveInt(raw.maxBytes, DEFAULT_TRACE_LIMITS.maxBytes),
  };
}

function truncate(value: string, maxChars: number): string {
  return value.length > maxChars ? value.slice(0, maxChars) : value;
}

function compactKey(key: string): string {
  return key.toLowerCase().replace(/[^a-z0-9]/g, "");
}

const SENSITIVE_QUERY_KEYS = new Set([
  "key",
  "code",
  "sig",
  "auth",
  "signature",
  "ticket",
  "policy",
  "credential",
  "password",
  "passwd",
  "pwd",
  "secret",
  "token",
  "session",
  "cookie",
  "authorization",
  "apikey",
  "accesskey",
  "clientsecret",
]);

/** True when a query key/value pair must be dropped completely from a trace URL. */
export function isSensitiveTraceQueryKey(key: string): boolean {
  const compact = compactKey(key);
  if (!compact) return false;
  if (SENSITIVE_QUERY_KEYS.has(compact)) return true;
  return (
    compact.includes("token") ||
    compact.includes("secret") ||
    compact.includes("password") ||
    compact.includes("session") ||
    compact.includes("cookie") ||
    compact.includes("accesskey") ||
    compact.includes("apikey") ||
    compact.includes("credential")
  );
}

/**
 * Scrub one trace network URL: drop fragments/userinfo/sensitive query pairs, apply the shared
 * redactor to the remainder, keep only http/https URLs and bound the length.
 */
export function scrubTraceUrl(
  raw: string,
  maxChars: number = TRACE_MAX_STRING_CHARS_DEFAULT,
  secrets: readonly string[] = [],
): string | null {
  const text = String(raw ?? "").trim();
  if (!text) return null;
  const withoutFragment = text.split("#")[0] ?? "";
  const queryIndex = withoutFragment.indexOf("?");
  let base = queryIndex >= 0 ? withoutFragment.slice(0, queryIndex) : withoutFragment;
  const query = queryIndex >= 0 ? withoutFragment.slice(queryIndex + 1) : null;
  if (!/^https?:\/\//i.test(base)) return null;
  // Strip userinfo completely (scheme://user:pass@host -> scheme://host).
  const schemeIndex = base.indexOf("://");
  const authorityStart = schemeIndex + 3;
  const slashIndex = base.indexOf("/", authorityStart);
  const authorityEnd = slashIndex === -1 ? base.length : slashIndex;
  const authority = base.slice(authorityStart, authorityEnd);
  const atIndex = authority.lastIndexOf("@");
  if (atIndex >= 0) {
    base = `${base.slice(0, authorityStart)}${authority.slice(atIndex + 1)}${base.slice(authorityEnd)}`;
  }
  const kept: string[] = [];
  if (query !== null) {
    for (const pair of query.split("&")) {
      if (!pair) continue;
      const rawKey = pair.split("=")[0] ?? "";
      let decodedKey = rawKey;
      try {
        decodedKey = decodeURIComponent(rawKey.replace(/\+/g, " "));
      } catch {
        decodedKey = rawKey;
      }
      if (isSensitiveTraceQueryKey(decodedKey)) continue;
      const safePair = redactSecrets(pair, secrets);
      if (safePair && !safePair.includes("[REDACTED]")) kept.push(safePair);
    }
  }
  let rebuilt = kept.length > 0 ? `${base}?${kept.join("&")}` : base;
  rebuilt = redactSecrets(rebuilt, secrets);
  if (!/^https?:\/\//i.test(rebuilt)) return null;
  return truncate(rebuilt, Math.max(8, maxChars));
}

function normalizeConsoleLevel(level: unknown): TraceLogLevel {
  const value = String(level ?? "").toLowerCase();
  if (value === "warn" || value === "warning") return "warn";
  if (value === "error" || value === "assert" || value === "fatal") return "error";
  return "info";
}

function normalizeActionKind(kind: unknown): TraceActionKind | null {
  const value = String(kind ?? "").toLowerCase();
  if (value === "click" || value === "key" || value === "navigation") return value;
  return null;
}

function sanitizeText(value: unknown, maxChars: number, secrets: readonly string[]): string {
  return truncate(redactSecrets(String(value ?? ""), secrets), maxChars);
}

function normalizeTimestamp(value: unknown): number | null {
  if (typeof value !== "number" || !Number.isFinite(value) || value < 0) return null;
  return Math.round(value);
}

function sanitizeConsoleEntry(
  raw: unknown,
  maxChars: number,
  secrets: readonly string[],
): TraceConsoleEntry | null {
  if (!isRecord(raw)) return null;
  const timestamp = normalizeTimestamp(raw.timestamp_ms);
  if (timestamp === null) return null;
  if (typeof raw.message !== "string" && typeof raw.message !== "number") return null;
  return {
    level: normalizeConsoleLevel(raw.level),
    timestamp_ms: timestamp,
    message: sanitizeText(raw.message, maxChars, secrets),
  };
}

function sanitizeNetworkEntry(
  raw: unknown,
  maxChars: number,
  secrets: readonly string[],
): TraceNetworkEntry | null {
  if (!isRecord(raw)) return null;
  const methodRaw = typeof raw.method === "string" ? raw.method.trim().toUpperCase() : "";
  if (!methodRaw || methodRaw.length > 16 || !/^[A-Z-]+$/.test(methodRaw)) return null;
  if (typeof raw.url !== "string") return null;
  const url = scrubTraceUrl(raw.url, maxChars, secrets);
  if (!url) return null;
  const entry: TraceNetworkEntry = { method: methodRaw, url };
  if (
    typeof raw.status === "number" &&
    Number.isInteger(raw.status) &&
    raw.status >= 0 &&
    raw.status <= 65535
  ) {
    entry.status = raw.status;
  }
  if (typeof raw.duration_ms === "number" && Number.isFinite(raw.duration_ms) && raw.duration_ms >= 0) {
    entry.duration_ms = Math.round(raw.duration_ms);
  }
  return entry;
}

function sanitizeActionEntry(
  raw: unknown,
  maxChars: number,
  secrets: readonly string[],
): TraceActionEntry | null {
  if (!isRecord(raw)) return null;
  const kind = normalizeActionKind(raw.kind);
  if (!kind) return null;
  const timestamp = normalizeTimestamp(raw.timestamp_ms);
  if (timestamp === null) return null;
  const entry: TraceActionEntry = { kind, timestamp_ms: timestamp };
  // Keystroke/typed text is never kept: key actions drop any target/text/key fields.
  if (kind !== "key" && typeof raw.target === "string") {
    const urlTarget = /^\s*https?:\/\//i.test(raw.target)
      ? scrubTraceUrl(raw.target.trim(), maxChars, secrets)
      : null;
    const target = urlTarget ?? sanitizeText(raw.target, maxChars, secrets);
    if (target) entry.target = target;
  }
  return entry;
}

function traceBytes(document: TraceDocument): number {
  return new TextEncoder().encode(stableStringify(document)).length;
}

/**
 * Scrub an untrusted trace JSON value into canonical TraceDocument v1. Only allowlisted fields
 * are copied; secrets are redacted with the shared redactor. Entry counts are truncated to the
 * configured cap and the document is trimmed to fit the byte cap.
 */
export function scrubTraceDocument(raw: unknown, options: ScrubTraceOptions = {}): ScrubbedTrace {
  const limits = effectiveLimits(options);
  const secrets = options.secrets ?? [];
  if (!isRecord(raw)) throw new TraceScrubError("malformed_trace", "Trace must be a JSON object.");
  if (raw.version !== TRACE_SCHEMA_VERSION) {
    if (typeof raw.version === "number") {
      throw new TraceScrubError("unsupported_version", "Unsupported trace version.");
    }
    throw new TraceScrubError("malformed_trace", "Trace version 1 is required.");
  }
  let truncated = false;
  const rawConsole = raw.console === undefined ? [] : raw.console;
  const rawNetwork = raw.network === undefined ? [] : raw.network;
  const rawActions = raw.actions === undefined ? [] : raw.actions;
  if (!Array.isArray(rawConsole) || !Array.isArray(rawNetwork) || !Array.isArray(rawActions)) {
    throw new TraceScrubError("malformed_trace", "Trace sections must be arrays.");
  }
  const capList = (items: readonly unknown[]): readonly unknown[] => {
    if (items.length > limits.maxEntriesPerSection) {
      truncated = true;
      return items.slice(0, limits.maxEntriesPerSection);
    }
    return items;
  };
  const consoleEntries: TraceConsoleEntry[] = [];
  for (const item of capList(rawConsole)) {
    const entry = sanitizeConsoleEntry(item, limits.maxStringChars, secrets);
    if (entry) consoleEntries.push(entry);
  }
  const networkEntries: TraceNetworkEntry[] = [];
  for (const item of capList(rawNetwork)) {
    const entry = sanitizeNetworkEntry(item, limits.maxStringChars, secrets);
    if (entry) networkEntries.push(entry);
  }
  const actionEntries: TraceActionEntry[] = [];
  for (const item of capList(rawActions)) {
    const entry = sanitizeActionEntry(item, limits.maxStringChars, secrets);
    if (entry) actionEntries.push(entry);
  }
  const document: TraceDocument = {
    version: TRACE_SCHEMA_VERSION,
    console: consoleEntries,
    network: networkEntries,
    actions: actionEntries,
  };
  // Deterministically trim tail entries from the largest section until within the byte cap.
  let guard = 0;
  while (traceBytes(document) > limits.maxBytes) {
    truncated = true;
    guard += 1;
    if (guard > 100_000) {
      throw new TraceScrubError("too_large", "Trace exceeds the configured size cap.");
    }
    const counts: Array<[TraceConsoleEntry[] | TraceNetworkEntry[] | TraceActionEntry[], number]> = [
      [document.console, document.console.length],
      [document.network, document.network.length],
      [document.actions, document.actions.length],
    ];
    counts.sort((a, b) => b[1] - a[1]);
    const largest = counts[0];
    if (!largest || largest[1] === 0) break;
    largest[0].pop();
  }
  const bytes = traceBytes(document);
  if (bytes > limits.maxBytes) {
    throw new TraceScrubError("too_large", "Trace exceeds the configured size cap.");
  }
  return {
    document,
    summary: {
      console_count: document.console.length,
      network_count: document.network.length,
      action_count: document.actions.length,
      bytes,
      truncated,
      redacted: true,
    },
  };
}

/** Strict validation for stored/imported scrubbed TraceDocument v1 values. */
export function validateTraceDocument(input: unknown): ValidationLike<TraceDocument> {
  const issues: Array<{ path: string; code: string; message: string }> = [];
  const add = (path: string, code: string, message: string): void => {
    issues.push({ path, code, message });
  };
  if (!isRecord(input)) {
    add("", "invalid_format", "Trace must be an object.");
    return { ok: false, issues };
  }
  for (const key of Object.keys(input)) {
    if (key !== "version" && key !== "console" && key !== "network" && key !== "actions") {
      add(`/${key}`, "unknown_field", "Unknown trace field.");
    }
  }
  if (input.version !== TRACE_SCHEMA_VERSION) {
    add("/version", "invalid_enum", "Trace version must be 1.");
  }
  const validateArray = (
    key: "console" | "network" | "actions",
  ): unknown[] => {
    const value = input[key];
    if (value === undefined) return [];
    if (!Array.isArray(value)) {
      add(`/${key}`, "invalid_format", `Trace ${key} must be an array.`);
      return [];
    }
    if (value.length > TRACE_MAX_ENTRIES_DEFAULT) {
      add(`/${key}`, "too_long", `At most ${TRACE_MAX_ENTRIES_DEFAULT} trace entries are allowed.`);
    }
    return value;
  };
  const consoleRaw = validateArray("console");
  consoleRaw.forEach((entry, index) => {
    const path = `/console/${index}`;
    if (!isRecord(entry)) return add(path, "invalid_format", "Console entry must be an object.");
    for (const key of Object.keys(entry)) {
      if (!["level", "timestamp_ms", "message"].includes(key)) {
        add(`${path}/${key}`, "unknown_field", "Unknown console field.");
      }
    }
    if (!["info", "warn", "error"].includes(String(entry.level))) {
      add(`${path}/level`, "invalid_enum", "Console level must be info, warn or error.");
    }
    if (typeof entry.timestamp_ms !== "number" || !Number.isInteger(entry.timestamp_ms) || entry.timestamp_ms < 0) {
      add(`${path}/timestamp_ms`, "invalid_format", "Console timestamp_ms must be a non-negative integer.");
    }
    if (typeof entry.message !== "string" || entry.message.length > TRACE_MAX_STRING_CHARS_DEFAULT) {
      add(`${path}/message`, "invalid_format", "Console message must be a bounded string.");
    }
  });
  const networkRaw = validateArray("network");
  networkRaw.forEach((entry, index) => {
    const path = `/network/${index}`;
    if (!isRecord(entry)) return add(path, "invalid_format", "Network entry must be an object.");
    for (const key of Object.keys(entry)) {
      if (!["method", "url", "status", "duration_ms"].includes(key)) {
        add(`${path}/${key}`, "unknown_field", "Unknown network field.");
      }
    }
    if (typeof entry.method !== "string" || !/^[A-Z-]{1,16}$/.test(entry.method)) {
      add(`${path}/method`, "invalid_format", "Network method must be an uppercase HTTP method.");
    }
    if (
      typeof entry.url !== "string" ||
      entry.url.length > TRACE_MAX_STRING_CHARS_DEFAULT ||
      !/^https?:\/\//i.test(entry.url)
    ) {
      add(`${path}/url`, "invalid_format", "Network URL must be an http(s) URL.");
    }
    if (entry.status !== undefined && (typeof entry.status !== "number" || !Number.isInteger(entry.status) || entry.status < 0 || entry.status > 65535)) {
      add(`${path}/status`, "invalid_format", "Network status must be a valid HTTP status.");
    }
    if (entry.duration_ms !== undefined && (typeof entry.duration_ms !== "number" || !Number.isInteger(entry.duration_ms) || entry.duration_ms < 0)) {
      add(`${path}/duration_ms`, "invalid_format", "Network duration_ms must be a non-negative integer.");
    }
  });
  const actionsRaw = validateArray("actions");
  actionsRaw.forEach((entry, index) => {
    const path = `/actions/${index}`;
    if (!isRecord(entry)) return add(path, "invalid_format", "Action entry must be an object.");
    for (const key of Object.keys(entry)) {
      if (!["kind", "timestamp_ms", "target"].includes(key)) {
        add(`${path}/${key}`, "unknown_field", "Unknown action field.");
      }
    }
    if (!["click", "key", "navigation"].includes(String(entry.kind))) {
      add(`${path}/kind`, "invalid_enum", "Action kind must be click, key or navigation.");
    }
    if (typeof entry.timestamp_ms !== "number" || !Number.isInteger(entry.timestamp_ms) || entry.timestamp_ms < 0) {
      add(`${path}/timestamp_ms`, "invalid_format", "Action timestamp_ms must be a non-negative integer.");
    }
    if (entry.target !== undefined && (typeof entry.target !== "string" || entry.target.length > TRACE_MAX_STRING_CHARS_DEFAULT)) {
      add(`${path}/target`, "invalid_format", "Action target must be a bounded string.");
    }
    if (entry.kind === "key" && entry.target !== undefined) {
      add(`${path}/target`, "invalid_value", "Key actions never keep target/keystroke text.");
    }
  });
  if (issues.length > 0) return { ok: false, issues };
  return { ok: true, value: input as unknown as TraceDocument, issues: [] };
}

export interface ValidationLike<T> {
  ok: boolean;
  value?: T;
  issues: Array<{ path: string; code: string; message: string }>;
}

export function emptyTraceDocument(): TraceDocument {
  return { version: TRACE_SCHEMA_VERSION, console: [], network: [], actions: [] };
}

/** Deterministic canonical JSON for a TraceDocument (fixed field order). */
export function traceDocumentToJson(document: TraceDocument): string {
  const canonical: TraceDocument = {
    version: TRACE_SCHEMA_VERSION,
    console: document.console.map((entry) => ({
      level: entry.level,
      timestamp_ms: entry.timestamp_ms,
      message: entry.message,
    })),
    network: document.network.map((entry) => ({
      method: entry.method,
      url: entry.url,
      ...(entry.status !== undefined ? { status: entry.status } : {}),
      ...(entry.duration_ms !== undefined ? { duration_ms: entry.duration_ms } : {}),
    })),
    actions: document.actions.map((entry) => ({
      kind: entry.kind,
      timestamp_ms: entry.timestamp_ms,
      ...(entry.kind !== "key" && entry.target !== undefined ? { target: entry.target } : {}),
    })),
  };
  return JSON.stringify(canonical);
}

export function traceDocumentSummary(document: TraceDocument): TraceSummary {
  return {
    console_count: document.console.length,
    network_count: document.network.length,
    action_count: document.actions.length,
    bytes: traceBytes(document),
    truncated: false,
    redacted: true,
  };
}

/** Redact an already-scrubbed trace document again defensively (idempotent). */
export function redactTraceDocument(
  document: TraceDocument,
  options: ScrubTraceOptions = {},
): TraceDocument {
  return scrubTraceDocument(document, options).document;
}

export interface TraceCollectorOptions extends ScrubTraceOptions {
  nowMs?: () => number;
  startMs?: number;
}

interface PendingRequest {
  method: string;
  url: string;
  timestampMs: number;
  status?: number;
  finished?: boolean;
  entryIndex?: number;
}

/**
 * Bounded, scrubbed in-memory trace collector used while a debugger/action trace session is
 * active. Everything added is normalized/redacted immediately; headers/cookies/keystrokes are
 * dropped at the boundary.
 */
export class TraceCollector {
  readonly #limits: TraceLimits;
  readonly #secrets: readonly string[];
  readonly #now: () => number;
  readonly #startedAt: number;
  readonly #console: TraceConsoleEntry[] = [];
  readonly #network: TraceNetworkEntry[] = [];
  readonly #actions: TraceActionEntry[] = [];
  readonly #pending = new Map<string, PendingRequest>();
  #truncated = false;
  #bytes = 0;

  constructor(options: TraceCollectorOptions = {}) {
    this.#limits = effectiveLimits(options);
    this.#secrets = options.secrets ?? [];
    this.#now = options.nowMs ?? (() => Date.now());
    this.#startedAt = options.startMs ?? this.#now();
  }

  elapsedMs(): number {
    return Math.max(0, Math.round(this.#now() - this.#startedAt));
  }

  #push<T>(list: T[], entry: T, maxEntries: number): boolean {
    if (list.length >= maxEntries) {
      this.#truncated = true;
      return false;
    }
    list.push(entry);
    this.#recomputeBytes();
    return true;
  }

  #recomputeBytes(): void {
    this.#bytes = traceBytes(this.#documentUnchecked());
  }

  #documentUnchecked(): TraceDocument {
    return { version: TRACE_SCHEMA_VERSION, console: this.#console, network: this.#network, actions: this.#actions };
  }

  isTruncated(): boolean {
    return this.#truncated;
  }

  addConsole(level: unknown, message: unknown, timestampMs?: number): boolean {
    const timestamp = normalizeTimestamp(timestampMs ?? this.elapsedMs()) ?? 0;
    const entry: TraceConsoleEntry = {
      level: normalizeConsoleLevel(level),
      timestamp_ms: timestamp,
      message: sanitizeText(message, this.#limits.maxStringChars, this.#secrets),
    };
    return this.#push(this.#console, entry, this.#limits.maxEntriesPerSection);
  }

  addNetwork(input: {
    method?: unknown;
    url?: unknown;
    status?: unknown;
    duration_ms?: unknown;
    timestamp_ms?: number;
    headers?: unknown;
    cookies?: unknown;
    body?: unknown;
  }): boolean {
    const raw = {
      method: input.method,
      url: input.url,
      status: input.status,
      duration_ms: input.duration_ms,
    };
    const entry = sanitizeNetworkEntry(raw, this.#limits.maxStringChars, this.#secrets);
    if (!entry) return false;
    return this.#push(this.#network, entry, this.#limits.maxEntriesPerSection);
  }

  addAction(kind: unknown, target?: unknown, timestampMs?: number): boolean {
    const timestamp = normalizeTimestamp(timestampMs ?? this.elapsedMs()) ?? 0;
    const entry = sanitizeActionEntry(
      { kind, timestamp_ms: timestamp, target: kind === "key" ? undefined : target },
      this.#limits.maxStringChars,
      this.#secrets,
    );
    if (!entry) return false;
    return this.#push(this.#actions, entry, this.#limits.maxEntriesPerSection);
  }

  addNavigation(url: unknown, timestampMs?: number): boolean {
    const scrubbed = scrubTraceUrl(String(url ?? ""), this.#limits.maxStringChars, this.#secrets);
    if (!scrubbed) return false;
    let target = scrubbed;
    try {
      const parsed = new URL(scrubbed);
      target = `${parsed.origin}${parsed.pathname}`;
    } catch {
      target = scrubbed;
    }
    return this.addAction("navigation", target, timestampMs);
  }

  #findEntryIndex(requestId: string): number | undefined {
    return this.#pending.get(requestId)?.entryIndex;
  }

  /**
   * Consume a Chrome debugger protocol event. Only allowlisted metadata is extracted:
   * Network method/url/status/duration, console message text, top-level navigation. Request
   * headers, cookies, post data, response bodies and object previews are ignored.
   */
  ingestDebuggerEvent(method: string, params: unknown, timestampMs?: number): void {
    if (!isRecord(params)) return;
    if (method === "Network.requestWillBeSent") {
      const request = isRecord(params.request) ? params.request : {};
      const requestId = typeof params.requestId === "string" ? params.requestId : "";
      const url = typeof request.url === "string" ? request.url : "";
      const methodRaw = typeof request.method === "string" ? request.method.trim().toUpperCase() : "GET";
      const entry = sanitizeNetworkEntry(
        { method: methodRaw, url },
        this.#limits.maxStringChars,
        this.#secrets,
      );
      if (!entry) return;
      if (this.#network.length >= this.#limits.maxEntriesPerSection) {
        this.#truncated = true;
        return;
      }
      const entryIndex = this.#network.length;
      this.#network.push(entry);
      if (requestId && this.#pending.size < TRACE_MAX_PENDING_REQUESTS) {
        this.#pending.set(requestId, {
          method: entry.method,
          url: entry.url,
          timestampMs: normalizeTimestamp(timestampMs ?? this.elapsedMs()) ?? 0,
          entryIndex,
        });
      } else {
        this.#pending.delete(requestId);
      }
      this.#recomputeBytes();
      return;
    }
    if (method === "Network.responseReceived") {
      const requestId = typeof params.requestId === "string" ? params.requestId : "";
      const response = isRecord(params.response) ? params.response : {};
      const pending = this.#pending.get(requestId);
      if (!pending || pending.entryIndex === undefined) return;
      const entry = this.#network[pending.entryIndex];
      if (!entry) return;
      const status = typeof response.status === "number" && Number.isInteger(response.status) ? response.status : null;
      if (status !== null && status >= 0 && status <= 65535) entry.status = status;
      this.#recomputeBytes();
      return;
    }
    if (method === "Network.loadingFinished" || method === "Network.loadingFailed") {
      const requestId = typeof params.requestId === "string" ? params.requestId : "";
      const pending = this.#pending.get(requestId);
      if (!pending || pending.entryIndex === undefined) return;
      const entry = this.#network[pending.entryIndex];
      if (entry) {
        const now = normalizeTimestamp(timestampMs ?? this.elapsedMs()) ?? pending.timestampMs;
        entry.duration_ms = Math.max(0, now - pending.timestampMs);
      }
      this.#pending.delete(requestId);
      this.#recomputeBytes();
      return;
    }
    if (method === "Runtime.consoleAPICalled") {
      const type = typeof params.type === "string" ? params.type : "log";
      const args = Array.isArray(params.args) ? params.args : [];
      const text = args
        .slice(0, 20)
        .map((arg) => {
          if (!isRecord(arg)) return "";
          if (typeof arg.value === "string" || typeof arg.value === "number" || typeof arg.value === "boolean") {
            return String(arg.value);
          }
          if (typeof arg.description === "string") return arg.description;
          return "";
        })
        .filter(Boolean)
        .join(" ");
      this.addConsole(type, text, timestampMs);
      return;
    }
    if (method === "Log.entryAdded") {
      const entry = isRecord(params.entry) ? params.entry : {};
      this.addConsole(entry.level, entry.text, timestampMs);
      return;
    }
    if (method === "Page.frameNavigated") {
      const frame = isRecord(params.frame) ? params.frame : {};
      if (typeof frame.parentId === "string" && frame.parentId) return;
      if (typeof frame.url === "string") this.addNavigation(frame.url, timestampMs);
    }
  }

  /** Snapshot + scrubbed canonical document; streaming in-memory entries are re-scrubbed. */
  snapshot(): ScrubbedTrace {
    const raw = this.#documentUnchecked();
    const scrubbed = scrubTraceDocument(raw, {
      limits: this.#limits,
      secrets: this.#secrets,
    });
    if (this.#truncated) scrubbed.summary.truncated = true;
    return scrubbed;
  }

  toDocument(): TraceDocument {
    return this.snapshot().document;
  }

  reset(): void {
    this.#console.length = 0;
    this.#network.length = 0;
    this.#actions.length = 0;
    this.#pending.clear();
    this.#truncated = false;
    this.#bytes = 0;
  }
}

export interface TraceActionMessageInput {
  kind?: unknown;
  target?: unknown;
  timestamp_ms?: unknown;
  key?: unknown;
  text?: unknown;
  value?: unknown;
  tabId?: unknown;
}

/**
 * Normalize an action message from the minimal isolated content script. Keystroke/key/text
 * fields are always discarded before the entry reaches the collector.
 */
export function sanitizeActionMessage(
  input: unknown,
  maxChars: number = TRACE_MAX_STRING_CHARS_DEFAULT,
): { kind: TraceActionKind; target?: string; timestamp_ms?: number } | null {
  if (!isRecord(input)) return null;
  const kind = normalizeActionKind(input.kind);
  if (!kind) return null;
  const timestamp = normalizeTimestamp(input.timestamp_ms);
  const target =
    kind === "key" || typeof input.target !== "string"
      ? undefined
      : truncate(redactSecrets(input.target), maxChars);
  return {
    kind,
    ...(target ? { target } : {}),
    ...(timestamp !== null ? { timestamp_ms: timestamp } : {}),
  };
}

/** Create a new trace draft/trace id helper for tests. */
export function newTraceDraftId(nowMs: number = Date.now()): string {
  return newUuidV7(nowMs);
}

export function isTraceDraftId(value: unknown): value is string {
  return typeof value === "string" && isUuidV7(value);
}

export { MAX_SUMMARY_LENGTH };

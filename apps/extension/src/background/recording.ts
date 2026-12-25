/**
 * Background recording/video/trace orchestrator (P5-04).
 *
 * Chrome APIs are injected so the whole explicit-consent lifecycle is testable under Node:
 * start requires `userInitiated === true`, requests optional `tabCapture`/`offscreen` permissions,
 * obtains a tab stream id, drives the offscreen document/MediaRecorder and optionally attaches the
 * `debugger` trace collector. It enforces bounded chunk/size/duration metadata, persists scrubbed
 * recording/trace drafts in injectable storage, recovers/reconciles MV3 service-worker restarts
 * from session storage, and cleans up on stop/cancel/tab close/navigation/panel close.
 */
import { newUuidV7, type Viewport } from "@atrium/annotations";
import { MSG, isRecord } from "../lib/messages.ts";
import {
  MAX_VIDEO_BYTES,
  MAX_VIDEO_DIMENSION,
  MAX_VIDEO_DURATION_MS,
  MAX_VIDEO_FPS,
  MAX_VIDEO_FRAME_COUNT,
  RECORDING_SESSION_STORAGE_KEY,
  base64ToBytes,
  deleteRecordingItem,
  loadRecordingSession,
  loadRecordingStatus,
  normalizeRecordingStatus,
  persistRecordingSession,
  persistRecordingStatus,
  saveRecordingItem,
  type RecordingDraft,
  type RecordingMediaStore,
  type RecordingMime,
  type RecordingSession,
  type RecordingStatus,
  type TraceDraft,
  validateRecordingDraft,
  validateTraceDraft,
} from "../lib/recording-drafts.ts";
import { redactSecrets } from "../lib/redaction.ts";
import type { StorageAreaLike } from "../lib/storage.ts";
import {
  DEFAULT_RECORDING_CONFIG,
  normalizeContainerMime,
  resolveRecordingConfig,
  type RecordingConfig,
} from "../offscreen/recorder-core.ts";
import {
  TraceCollector,
  sanitizeActionMessage,
  scrubTraceDocument,
  type TraceDocument,
  type TraceLimits,
} from "./recording-trace.ts";

export class RecordingError extends Error {
  readonly code: string;
  readonly status: number | undefined;
  readonly details: unknown;

  constructor(code: string, message: string, options: { status?: number; details?: unknown } = {}) {
    super(redactSecrets(message));
    this.name = "RecordingError";
    this.code = code;
    this.status = options.status;
    this.details = options.details;
  }
}

export interface RecordingPermissionsBridge {
  contains(query: { permissions?: string[] }): Promise<boolean>;
  request(query: { permissions?: string[] }): Promise<boolean>;
  remove?(query: { permissions?: string[] }): Promise<boolean>;
}

export interface RecordingOffscreenBridge {
  ensureDocument(): Promise<void>;
  closeDocument(): Promise<void>;
  hasDocument(): Promise<boolean>;
  send(message: unknown): Promise<unknown>;
}

export interface RecordingTabCaptureBridge {
  getMediaStreamId(tabId: number): Promise<string>;
}

export interface RecordingDebuggerBridge {
  attach(target: { tabId: number }): Promise<void>;
  detach(target: { tabId: number }): Promise<void>;
  sendCommand(
    target: { tabId: number },
    method: string,
    params?: Record<string, unknown>,
  ): Promise<unknown>;
  onEvent(listener: (source: { tabId?: number }, method: string, params?: unknown) => void): void;
  onDetach(listener: (source: { tabId?: number }, reason: string) => void): void;
}

export interface RecordingTab {
  id?: number;
  windowId?: number;
  url?: string;
  title?: string;
}

export interface RecordingDeps {
  storage: StorageAreaLike;
  sessionStorage?: StorageAreaLike;
  mediaStore: RecordingMediaStore;
  permissions?: RecordingPermissionsBridge;
  offscreen?: RecordingOffscreenBridge;
  tabCapture?: RecordingTabCaptureBridge;
  debugger?: RecordingDebuggerBridge;
  injectActionTrace?(tabId: number): Promise<void>;
  stopActionTrace?(tabId: number): Promise<void>;
  getTab?(tabId: number): Promise<RecordingTab>;
  readViewport?(tabId: number): Promise<Viewport>;
  now?: () => number;
  newId?: () => string;
  config?: Partial<RecordingConfig>;
  traceLimits?: Partial<TraceLimits>;
}

export interface StartRecordingInput {
  tab?: RecordingTab;
  tabId?: number;
  viewport?: Viewport;
  attachTrace?: boolean;
  userInitiated?: boolean;
}

export interface StartTraceInput {
  tab?: RecordingTab;
  tabId?: number;
  viewport?: Viewport;
  userInitiated?: boolean;
}

interface ActiveTrace {
  recordingId: string;
  tabId: number;
  collector: TraceCollector;
  attached: boolean;
}

const OPTIONAL_RECORDING_PERMISSIONS = ["tabCapture", "offscreen"] as const;
const DEFAULT_VIEWPORT: Viewport = {
  width: 1280,
  height: 720,
  device_scale_factor: 1,
  scroll_x: 0,
  scroll_y: 0,
};

function isCapturableTab(tab: RecordingTab | undefined): tab is RecordingTab & { id: number; windowId: number } {
  return (
    typeof tab?.id === "number" &&
    typeof tab.windowId === "number" &&
    typeof tab.url === "string" &&
    /^https?:\/\//i.test(tab.url)
  );
}

function sanitizeViewport(raw: unknown): Viewport {
  if (isRecord(raw)) {
    const { width, height, device_scale_factor, scroll_x, scroll_y } = raw;
    if (
      typeof width === "number" &&
      Number.isInteger(width) &&
      width > 0 &&
      typeof height === "number" &&
      Number.isInteger(height) &&
      height > 0 &&
      typeof device_scale_factor === "number" &&
      Number.isFinite(device_scale_factor) &&
      device_scale_factor > 0 &&
      device_scale_factor <= 8 &&
      typeof scroll_x === "number" &&
      Number.isFinite(scroll_x) &&
      scroll_x >= 0 &&
      typeof scroll_y === "number" &&
      Number.isFinite(scroll_y) &&
      scroll_y >= 0
    ) {
      return { width, height, device_scale_factor, scroll_x, scroll_y };
    }
  }
  return { ...DEFAULT_VIEWPORT };
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "Unexpected recording error.";
}

export class RecordingManager {
  readonly mediaStore: RecordingMediaStore;
  readonly #deps: RecordingDeps;
  #statusReady = false;
  #status: RecordingStatus;
  #activeTrace: ActiveTrace | null = null;
  #pendingVideoTrace: TraceDocument | null = null;
  #stopInFlight = false;
  #suppressDetach = false;
  #traceDraftId: string | null = null;

  constructor(deps: RecordingDeps) {
    this.#deps = deps;
    this.mediaStore = deps.mediaStore;
    this.#status = normalizeRecordingStatus(null);
    deps.debugger?.onEvent((source, method, params) => {
      this.handleDebuggerEvent(source, method, params);
    });
    deps.debugger?.onDetach((source, reason) => {
      void this.handleDebuggerDetach(source, reason);
    });
  }

  #now(): number {
    return this.#deps.now?.() ?? Date.now();
  }

  #newId(): string {
    const id = this.#deps.newId?.() ?? newUuidV7(this.#now());
    return id;
  }

  #config(): RecordingConfig {
    return resolveRecordingConfig(this.#deps.config);
  }

  #sessionStore(): StorageAreaLike {
    return this.#deps.sessionStorage ?? this.#deps.storage;
  }

  async #loadStatus(): Promise<RecordingStatus> {
    if (!this.#statusReady) {
      this.#status = await loadRecordingStatus(this.#deps.storage);
      this.#statusReady = true;
    }
    return this.#status;
  }

  async getStatus(): Promise<RecordingStatus> {
    return { ...(await this.#loadStatus()), warnings: [...(await this.#loadStatus()).warnings] };
  }

  async #setStatus(patch: Partial<RecordingStatus>): Promise<RecordingStatus> {
    const current = await this.#loadStatus();
    const next = normalizeRecordingStatus({ ...current, ...patch });
    this.#status = await persistRecordingStatus(next, this.#deps.storage);
    this.#statusReady = true;
    return this.#status;
  }

  async #setError(code: string, message: string, kind: "video" | "trace" | null = null): Promise<RecordingStatus> {
    const current = await this.#loadStatus();
    return this.#setStatus({
      state: "error",
      kind: kind ?? current.kind,
      recording_id: null,
      draft_id: null,
      debugger_active: false,
      error: { code, message: redactSecrets(message) },
      warnings: current.warnings,
    });
  }

  #clearTraceState(): void {
    if (this.#activeTrace?.attached && this.#deps.debugger) {
      const target = { tabId: this.#activeTrace.tabId };
      this.#suppressDetach = true;
      void this.#deps.debugger.detach(target).catch(() => {}).finally(() => {
        this.#suppressDetach = false;
      });
    }
    this.#activeTrace = null;
  }

  async #detachDebugger(fallbackTabId?: number): Promise<void> {
    const active = this.#activeTrace;
    this.#activeTrace = null;
    const tabId = active?.attached ? active.tabId : fallbackTabId;
    if (tabId === undefined || !this.#deps.debugger) return;
    this.#suppressDetach = true;
    try {
      await this.#deps.debugger.detach({ tabId });
    } catch {
      // debugger may already be detached (tab closed/navigation)
    } finally {
      this.#suppressDetach = false;
    }
  }

  async #stopActionTrace(tabId: number): Promise<void> {
    if (!this.#deps.stopActionTrace) return;
    try {
      await this.#deps.stopActionTrace(tabId);
    } catch {
      // content script/tab may be gone
    }
  }

  async #requestRecordingPermissions(): Promise<void> {
    const permissions = this.#deps.permissions;
    if (!permissions) return;
    const query = { permissions: [...OPTIONAL_RECORDING_PERMISSIONS] };
    let granted = false;
    try {
      granted = await permissions.contains(query);
      if (!granted) granted = await permissions.request(query);
    } catch {
      granted = false;
    }
    if (!granted) {
      throw new RecordingError(
        "permission_denied",
        "Recording permission (tabCapture/offscreen) was not granted.",
        { status: 403 },
      );
    }
  }

  async #releasePermissions(): Promise<void> {
    const permissions = this.#deps.permissions;
    if (!permissions?.remove) return;
    try {
      await permissions.remove({ permissions: [...OPTIONAL_RECORDING_PERMISSIONS] });
    } catch {
      // best effort; permission may already be gone
    }
  }

  async #attachDebuggerAndActions(recordingId: string, tabId: number): Promise<void> {
    const debuggerApi = this.#deps.debugger;
    if (!debuggerApi) {
      throw new RecordingError(
        "debugger_unavailable",
        "Debugger trace capture is unavailable in this browser.",
        { status: 422 },
      );
    }
    try {
      await debuggerApi.attach({ tabId });
      for (const method of ["Network.enable", "Runtime.enable", "Log.enable", "Page.enable"]) {
        try {
          await debuggerApi.sendCommand({ tabId }, method);
        } catch {
          if (method === "Network.enable") throw new Error("Network tracing could not be enabled.");
        }
      }
      if (this.#deps.injectActionTrace) await this.#deps.injectActionTrace(tabId);
    } catch (error) {
      this.#suppressDetach = true;
      try {
        await debuggerApi.detach({ tabId });
      } catch {
        // ignore
      } finally {
        this.#suppressDetach = false;
      }
      await this.#stopActionTrace(tabId);
      throw new RecordingError(
        "debugger_unavailable",
        `Debugger trace capture could not start: ${errorMessage(error)}`,
        { status: 422 },
      );
    }
    this.#activeTrace = {
      recordingId,
      tabId,
      collector: new TraceCollector({
        nowMs: () => this.#now(),
        limits: this.#deps.traceLimits,
      }),
      attached: true,
    };
  }

  async #tabFor(input: { tab?: RecordingTab; tabId?: number }): Promise<RecordingTab> {
    if (input.tab) return input.tab;
    if (typeof input.tabId === "number" && this.#deps.getTab) {
      try {
        return await this.#deps.getTab(input.tabId);
      } catch {
        throw new RecordingError("no_active_tab", "The selected tab is unavailable.", { status: 404 });
      }
    }
    throw new RecordingError("no_active_tab", "No active tab is available.", { status: 404 });
  }

  async #viewportFor(tabId: number, provided?: Viewport): Promise<Viewport> {
    if (provided) return sanitizeViewport(provided);
    if (this.#deps.readViewport) {
      try {
        return sanitizeViewport(await this.#deps.readViewport(tabId));
      } catch {
        return { ...DEFAULT_VIEWPORT };
      }
    }
    return { ...DEFAULT_VIEWPORT };
  }

  async #activeSession(): Promise<RecordingSession | null> {
    return loadRecordingSession(this.#sessionStore());
  }

  async startRecording(input: StartRecordingInput): Promise<RecordingStatus> {
    if (input.userInitiated !== true) {
      throw new RecordingError(
        "consent_required",
        "Recording starts only from an explicit user click.",
        { status: 422 },
      );
    }
    const current = await this.#loadStatus();
    const existingSession = await this.#activeSession();
    if (
      existingSession ||
      current.state === "recording" ||
      current.state === "processing" ||
      this.#activeTrace
    ) {
      throw new RecordingError("already_recording", "A recording or trace capture is already active.", {
        status: 409,
      });
    }
    const tab = await this.#tabFor(input);
    if (!isCapturableTab(tab)) {
      throw new RecordingError(
        "unsupported_page",
        "This page cannot be recorded; open an http(s) page.",
        { status: 422 },
      );
    }
    if (!this.#deps.offscreen || !this.#deps.tabCapture) {
      throw new RecordingError("recording_unavailable", "Tab recording is unavailable.", { status: 422 });
    }
    await this.#requestRecordingPermissions();
    const config = this.#config();
    const recordingId = this.#newId();
    const viewport = await this.#viewportFor(tab.id, input.viewport);
    let streamId: string;
    try {
      await this.#deps.offscreen.ensureDocument();
      streamId = await this.#deps.tabCapture.getMediaStreamId(tab.id);
      if (typeof streamId !== "string" || !streamId) throw new Error("No stream id returned.");
    } catch (error) {
      try {
        await this.#deps.offscreen.closeDocument();
      } catch {
        // ignore
      }
      await this.#releasePermissions();
      throw new RecordingError(
        "tab_capture_unavailable",
        `Could not start tab capture: ${errorMessage(error)}`,
        { status: 422 },
      );
    }
    if (input.attachTrace === true) {
      try {
        await this.#attachDebuggerAndActions(recordingId, tab.id);
      } catch (error) {
        try {
          await this.#deps.offscreen.closeDocument();
        } catch {
          // ignore
        }
        await this.#releasePermissions();
        throw error;
      }
    }
    const session: RecordingSession = {
      schema_version: 1,
      recording_id: recordingId,
      kind: "video",
      tab_id: tab.id,
      window_id: tab.windowId,
      started_at: this.#now(),
      attach_trace: input.attachTrace === true && this.#activeTrace !== null,
      url: tab.url ?? "",
      page_title: tab.title ?? "",
      viewport,
      media_key: recordingId,
      bytes_received: 0,
      chunks: 0,
    };
    try {
      await persistRecordingSession(session, this.#sessionStore());
      const response = await this.#deps.offscreen.send({
        type: MSG.offscreenRecordingStart,
        recordingId,
        tabId: tab.id,
        streamId,
        config,
      });
      if (isRecord(response) && response.ok === false) {
        throw new Error(typeof response.error === "string" ? response.error : "offscreen_rejected");
      }
    } catch (error) {
      await this.#detachDebugger();
      await this.#stopActionTrace(tab.id);
      try {
        await this.#deps.offscreen.closeDocument();
      } catch {
        // ignore
      }
      await this.#releasePermissions();
      await persistRecordingSession(null, this.#sessionStore());
      throw new RecordingError(
        "recording_unavailable",
        `Recording could not start: ${errorMessage(error)}`,
        { status: 422 },
      );
    }
    this.#stopInFlight = false;
    this.#pendingVideoTrace = null;
    return this.#setStatus({
      state: "recording",
      kind: "video",
      recording_id: recordingId,
      tab_id: tab.id,
      started_at: session.started_at,
      elapsed_ms: 0,
      warnings: [],
      error: null,
      draft_id: null,
      debugger_active: this.#activeTrace !== null,
      max_duration_ms: config.maxDurationMs,
      trace_entries: { console: 0, network: 0, actions: 0 },
    });
  }

  async startTrace(input: StartTraceInput): Promise<RecordingStatus> {
    if (input.userInitiated !== true) {
      throw new RecordingError(
        "consent_required",
        "Trace capture starts only from an explicit user click.",
        { status: 422 },
      );
    }
    const current = await this.#loadStatus();
    const existingSession = await this.#activeSession();
    if (
      existingSession ||
      current.state === "recording" ||
      current.state === "processing" ||
      this.#activeTrace
    ) {
      throw new RecordingError("already_recording", "A recording or trace capture is already active.", {
        status: 409,
      });
    }
    const tab = await this.#tabFor(input);
    if (!isCapturableTab(tab)) {
      throw new RecordingError(
        "unsupported_page",
        "This page cannot be traced; open an http(s) page.",
        { status: 422 },
      );
    }
    const viewport = await this.#viewportFor(tab.id, input.viewport);
    const recordingId = this.#newId();
    await this.#attachDebuggerAndActions(recordingId, tab.id);
    const session: RecordingSession = {
      schema_version: 1,
      recording_id: recordingId,
      kind: "trace",
      tab_id: tab.id,
      window_id: tab.windowId,
      started_at: this.#now(),
      attach_trace: true,
      url: tab.url ?? "",
      page_title: tab.title ?? "",
      viewport,
      media_key: null,
      bytes_received: 0,
      chunks: 0,
    };
    await persistRecordingSession(session, this.#sessionStore());
    this.#pendingVideoTrace = null;
    return this.#setStatus({
      state: "recording",
      kind: "trace",
      recording_id: recordingId,
      tab_id: tab.id,
      started_at: session.started_at,
      elapsed_ms: 0,
      warnings: [],
      error: null,
      draft_id: null,
      debugger_active: true,
      max_duration_ms: null,
      trace_entries: { console: 0, network: 0, actions: 0 },
    });
  }

  #traceCounts(collector: TraceCollector): { console: number; network: number; actions: number } {
    const snapshot = collector.snapshot();
    return {
      console: snapshot.summary.console_count,
      network: snapshot.summary.network_count,
      actions: snapshot.summary.action_count,
    };
  }

  async #refreshTraceStatus(collector: TraceCollector): Promise<void> {
    const current = await this.#loadStatus();
    const counts = this.#traceCounts(collector);
    const elapsed = collector.elapsedMs();
    await this.#setStatus({
      elapsed_ms: elapsed,
      trace_entries: counts,
      ...(current.state === "recording" ? {} : {}),
    });
  }

  handleDebuggerEvent(source: { tabId?: number }, method: string, params?: unknown): void {
    const active = this.#activeTrace;
    if (!active || source?.tabId !== active.tabId) return;
    active.collector.ingestDebuggerEvent(method, params, active.collector.elapsedMs());
    const counts = this.#traceCounts(active.collector);
    this.#status.trace_entries = counts;
    this.#status.elapsed_ms = active.collector.elapsedMs();
    void this.#setStatus({ trace_entries: counts, elapsed_ms: active.collector.elapsedMs() });
  }

  handleActionMessage(raw: unknown, tabId?: number): void {
    const active = this.#activeTrace;
    if (!active) return;
    if (typeof tabId === "number" && tabId !== active.tabId) return;
    const sanitized = sanitizeActionMessage(raw);
    if (!sanitized) return;
    active.collector.addAction(
      sanitized.kind,
      sanitized.kind === "key" ? undefined : sanitized.target,
      active.collector.elapsedMs(),
    );
    const counts = this.#traceCounts(active.collector);
    void this.#setStatus({ trace_entries: counts, elapsed_ms: active.collector.elapsedMs() });
  }

  async handleDebuggerDetach(source: { tabId?: number }, reason: string): Promise<void> {
    if (this.#suppressDetach) return;
    const active = this.#activeTrace;
    if (!active || source?.tabId !== active.tabId) return;
    active.attached = false;
    const session = await this.#activeSession();
    if (!session || session.recording_id !== active.recordingId) {
      this.#activeTrace = null;
      return;
    }
    if (session.kind === "trace") {
      await this.#finalizeTraceFromCollector(active.collector, [`debugger_detached:${reason}`]);
      return;
    }
    // Video recording continues; keep the partial scrubbed trace for completion.
    const snapshot = active.collector.snapshot();
    this.#pendingVideoTrace = snapshot.document;
    this.#activeTrace = null;
    const current = await this.#loadStatus();
    const warnings = [...current.warnings, `debugger_detached:${reason}`].slice(0, 10);
    await this.#setStatus({ debugger_active: false, warnings });
  }

  async stopRecording(): Promise<RecordingStatus> {
    const session = await this.#activeSession();
    if (!session) {
      throw new RecordingError("not_recording", "No recording is active.", { status: 409 });
    }
    if (session.kind === "trace") return this.stopTrace();
    if (this.#stopInFlight) return this.getStatus();
    const current = await this.#loadStatus();
    if (current.state !== "recording" && current.state !== "processing") {
      throw new RecordingError("not_recording", "No recording is active.", { status: 409 });
    }
    this.#stopInFlight = true;
    const active = this.#activeTrace;
    if (active && active.recordingId === session.recording_id && active.attached) {
      const snapshot = active.collector.snapshot();
      this.#pendingVideoTrace = snapshot.document;
    }
    await this.#detachDebugger();
    await this.#stopActionTrace(session.tab_id);
    await this.#setStatus({
      state: "processing",
      kind: "video",
      recording_id: session.recording_id,
      elapsed_ms: Math.max(0, this.#now() - session.started_at),
      debugger_active: false,
    });
    try {
      const response = await this.#deps.offscreen?.send({
        type: MSG.offscreenRecordingStop,
        recordingId: session.recording_id,
      });
      if (isRecord(response) && response.ok === false) {
        throw new Error(typeof response.error === "string" ? response.error : "offscreen_stop_failed");
      }
    } catch (error) {
      await this.#abortActive(session, "recording_stop_failed", `Recording could not stop cleanly: ${errorMessage(error)}`);
      throw new RecordingError("recording_stop_failed", `Recording could not stop cleanly: ${errorMessage(error)}`, {
        status: 500,
      });
    }
    return this.getStatus();
  }

  async stopTrace(): Promise<RecordingStatus> {
    const session = await this.#activeSession();
    if (!session || session.kind !== "trace") {
      throw new RecordingError("not_recording", "No trace capture is active.", { status: 409 });
    }
    const active = this.#activeTrace;
    if (!active || active.recordingId !== session.recording_id) {
      await this.#abortActive(session, "trace_unavailable", "The active trace collector is unavailable.");
      throw new RecordingError("trace_unavailable", "The active trace collector is unavailable.", { status: 409 });
    }
    await this.#setStatus({
      state: "processing",
      kind: "trace",
      recording_id: session.recording_id,
      elapsed_ms: active.collector.elapsedMs(),
      debugger_active: true,
    });
    await this.#finalizeTraceFromCollector(active.collector, []);
    return this.getStatus();
  }

  async #finalizeTraceFromCollector(collector: TraceCollector, warnings: string[]): Promise<RecordingStatus> {
    const session = await this.#activeSession();
    if (!session || session.kind !== "trace") {
      throw new RecordingError("not_recording", "No trace capture is active.", { status: 409 });
    }
    const now = this.#now();
    const snapshot = collector.snapshot();
    const traceDocument = snapshot.document;
    const draft: TraceDraft = {
      schema_version: 1,
      draft_id: session.recording_id,
      created_at: new Date(session.started_at).toISOString(),
      updated_at: new Date(now).toISOString(),
      kind: "trace",
      source: "extension",
      project_id: null,
      task_id: null,
      url: session.url,
      page_title: session.page_title,
      viewport: { ...session.viewport },
      media: { width: Math.max(1, session.viewport.width), height: Math.max(1, session.viewport.height) },
      annotations: [],
      summary: "",
      upload_state: "local",
      trace: traceDocument,
    };
    try {
      const valid = validateTraceDraft(draft);
      await saveRecordingItem(valid, { activate: true }, this.#deps.storage);
    } catch (error) {
      await this.#detachDebugger();
      await this.#stopActionTrace(session.tab_id);
      await persistRecordingSession(null, this.#sessionStore());
      return this.#setError("trace_finalize_failed", errorMessage(error), "trace");
    }
    await this.#detachDebugger();
    await this.#stopActionTrace(session.tab_id);
    await persistRecordingSession(null, this.#sessionStore());
    this.#activeTrace = null;
    this.#pendingVideoTrace = null;
    const current = await this.#loadStatus();
    const combinedWarnings = [...current.warnings, ...warnings].slice(0, 10);
    return this.#setStatus({
      state: "ready",
      kind: "trace",
      recording_id: session.recording_id,
      draft_id: session.recording_id,
      tab_id: null,
      elapsed_ms: Math.max(0, now - session.started_at),
      warnings: combinedWarnings,
      error: null,
      debugger_active: false,
      trace_entries: {
        console: snapshot.summary.console_count,
        network: snapshot.summary.network_count,
        actions: snapshot.summary.action_count,
      },
    });
  }

  async handleOffscreenMessage(raw: unknown): Promise<RecordingStatus> {
    if (!isRecord(raw) || typeof raw.type !== "string") {
      throw new RecordingError("malformed_request", "Malformed recording event.", { status: 400 });
    }
    const session = await this.#activeSession();
    const recordingId = typeof raw.recordingId === "string" ? raw.recordingId : null;
    if (!session || session.kind !== "video" || recordingId !== session.recording_id) {
      throw new RecordingError("not_recording", "No matching recording is active.", { status: 409 });
    }
    if (raw.type === MSG.recordingChunk) {
      return this.#handleChunk(session, raw);
    }
    if (raw.type === MSG.recordingWarningEvent) {
      const current = await this.#loadStatus();
      const detail = redactSecrets(typeof raw.detail === "string" ? raw.detail : "Recording warning.").slice(0, 200);
      const code = typeof raw.code === "string" ? raw.code.slice(0, 64) : "warning";
      const warnings = [...current.warnings, `${code}:${detail}`].slice(0, 10);
      return this.#setStatus({
        warnings,
        elapsed_ms: Math.max(0, this.#now() - session.started_at),
      });
    }
    if (raw.type === MSG.recordingStateEvent) return this.getStatus();
    if (raw.type === MSG.recordingErrorEvent) {
      const code = typeof raw.code === "string" && /^[a-z0-9_]{1,64}$/.test(raw.code) ? raw.code : "recording_failed";
      const message = redactSecrets(typeof raw.message === "string" ? raw.message : "Recording failed.").slice(0, 500);
      await this.#abortActive(session, code, message);
      return this.getStatus();
    }
    if (raw.type === MSG.recordingCompleteEvent) {
      return this.#finalizeVideoFromOffscreen(session, raw);
    }
    throw new RecordingError("unknown_message", "Unknown recording event.", { status: 400 });
  }

  async #handleChunk(session: RecordingSession, raw: Record<string, unknown>): Promise<RecordingStatus> {
    const data = typeof raw.data_base64 === "string" ? raw.data_base64 : "";
    if (!data) return this.getStatus();
    let bytes: Uint8Array;
    try {
      bytes = base64ToBytes(data);
    } catch {
      throw new RecordingError("malformed_request", "Recording chunk is not valid base64.", { status: 400 });
    }
    const config = this.#config();
    if (session.bytes_received + bytes.length > config.maxSizeBytes) {
      await this.#abortActive(session, "recording_too_large", "Recording exceeded the size cap.");
      return this.getStatus();
    }
    const mime = raw.mime === "video/mp4" || (typeof raw.mime === "string" && raw.mime.startsWith("video/mp4"))
      ? "video/mp4"
      : "video/webm";
    const key = session.media_key ?? session.recording_id;
    const copy = new Uint8Array(bytes.length);
    copy.set(bytes);
    await this.mediaStore.appendChunk(key, new Blob([copy.buffer], { type: mime }));
    const updated: RecordingSession = {
      ...session,
      media_key: key,
      bytes_received: session.bytes_received + bytes.length,
      chunks: session.chunks + 1,
    };
    await persistRecordingSession(updated, this.#sessionStore());
    return this.#setStatus({
      elapsed_ms: Math.max(0, this.#now() - session.started_at),
    });
  }

  async #finalizeVideoFromOffscreen(
    session: RecordingSession,
    raw: Record<string, unknown>,
  ): Promise<RecordingStatus> {
    const config = this.#config();
    const now = this.#now();
    const mime: RecordingMime = normalizeContainerMime(typeof raw.mime === "string" ? raw.mime : "video/webm");
    const width = typeof raw.width === "number" ? Math.round(raw.width) : NaN;
    const height = typeof raw.height === "number" ? Math.round(raw.height) : NaN;
    const durationMs = typeof raw.duration_ms === "number" ? Math.round(raw.duration_ms) : NaN;
    const fps = typeof raw.fps === "number" ? raw.fps : NaN;
    const frameCount = typeof raw.frame_count === "number" ? Math.round(raw.frame_count) : NaN;
    if (
      (mime !== "video/webm" && mime !== "video/mp4") ||
      !Number.isInteger(width) ||
      !Number.isInteger(height) ||
      width <= 0 ||
      height <= 0 ||
      width > MAX_VIDEO_DIMENSION ||
      height > MAX_VIDEO_DIMENSION ||
      !Number.isInteger(durationMs) ||
      durationMs <= 0 ||
      durationMs > MAX_VIDEO_DURATION_MS ||
      !Number.isFinite(fps) ||
      fps <= 0 ||
      fps > MAX_VIDEO_FPS ||
      !Number.isInteger(frameCount) ||
      frameCount <= 0 ||
      frameCount > MAX_VIDEO_FRAME_COUNT
    ) {
      await this.#abortActive(session, "recording_invalid_metadata", "The recorder returned invalid video metadata.");
      return this.getStatus();
    }
    const mediaKey = session.media_key ?? session.recording_id;
    let blob: Blob | null = null;
    try {
      blob = await this.mediaStore.get(mediaKey);
    } catch {
      blob = null;
    }
    if (!blob || blob.size <= 0) {
      await this.#abortActive(session, "recording_empty", "The recording did not contain any video data.");
      return this.getStatus();
    }
    if (blob.size > config.maxSizeBytes || blob.size > MAX_VIDEO_BYTES) {
      await this.#abortActive(session, "recording_too_large", "Recording exceeded the size cap.");
      return this.getStatus();
    }
    const traceSnapshot =
      this.#pendingVideoTrace ?? (this.#activeTrace?.collector.snapshot().document ?? null);
    await this.#detachDebugger();
    await this.#stopActionTrace(session.tab_id);
    const draft: RecordingDraft = {
      schema_version: 1,
      draft_id: session.recording_id,
      created_at: new Date(session.started_at).toISOString(),
      updated_at: new Date(now).toISOString(),
      kind: "video",
      source: "extension",
      project_id: null,
      task_id: null,
      url: session.url,
      page_title: session.page_title,
      viewport: { ...session.viewport },
      media: {
        mime,
        size_bytes: blob.size,
        width,
        height,
        duration_ms: Math.min(durationMs, config.maxDurationMs),
        fps,
        frame_count: Math.min(frameCount, config.maxFrameCount),
      },
      annotations: [],
      summary: "",
      upload_state: "local",
      ...(traceSnapshot ? { trace: traceSnapshot } : {}),
    };
    try {
      const valid = validateRecordingDraft(draft);
      await saveRecordingItem(valid, { activate: true }, this.#deps.storage);
    } catch (error) {
      await this.#abortActive(session, "recording_finalize_failed", errorMessage(error));
      return this.getStatus();
    }
    const current = await this.#loadStatus();
    const extraWarnings = Array.isArray(raw.warnings)
      ? raw.warnings
          .filter((entry): entry is Record<string, unknown> => isRecord(entry))
          .map((entry) => `${String(entry.code ?? "warning")}:${String(entry.detail ?? "")}`)
      : [];
    const warnings = [...new Set([...current.warnings, ...extraWarnings])].slice(0, 10);
    await persistRecordingSession(null, this.#sessionStore());
    try {
      await this.#deps.offscreen?.closeDocument();
    } catch {
      // ignore
    }
    await this.#releasePermissions();
    this.#activeTrace = null;
    this.#pendingVideoTrace = null;
    this.#stopInFlight = false;
    return this.#setStatus({
      state: "ready",
      kind: "video",
      recording_id: session.recording_id,
      draft_id: session.recording_id,
      tab_id: null,
      started_at: null,
      elapsed_ms: draft.media.duration_ms,
      warnings,
      error: null,
      debugger_active: false,
    });
  }

  async #abortActive(session: RecordingSession, code: string, message: string): Promise<void> {
    try {
      if (session.kind === "video") {
        await this.#deps.offscreen?.send({
          type: MSG.offscreenRecordingCancel,
          recordingId: session.recording_id,
        });
        await this.#deps.offscreen?.closeDocument();
      }
    } catch {
      // ignore
    }
    await this.#detachDebugger(session.attach_trace ? session.tab_id : undefined);
    await this.#stopActionTrace(session.tab_id);
    try {
      await this.mediaStore.delete(session.media_key ?? session.recording_id);
    } catch {
      // ignore
    }
    await persistRecordingSession(null, this.#sessionStore());
    await this.#releasePermissions();
    this.#activeTrace = null;
    this.#pendingVideoTrace = null;
    this.#stopInFlight = false;
    await this.#setError(
      code,
      redactSecrets(message).slice(0, 500),
      session.kind,
    );
  }

  async cancelRecording(): Promise<RecordingStatus> {
    const session = await this.#activeSession();
    if (!session) {
      const current = await this.#loadStatus();
      if (current.state === "error" || current.state === "ready") {
        return current;
      }
      return this.#setStatus({
        state: "idle",
        kind: null,
        recording_id: null,
        tab_id: null,
        started_at: null,
        elapsed_ms: 0,
        warnings: [],
        error: null,
        draft_id: null,
        debugger_active: false,
        max_duration_ms: null,
        trace_entries: { console: 0, network: 0, actions: 0 },
      });
    }
    try {
      if (session.kind === "video") {
        await this.#deps.offscreen?.send({
          type: MSG.offscreenRecordingCancel,
          recordingId: session.recording_id,
        });
      }
    } catch {
      // ignore
    }
    try {
      if (session.kind === "video") await this.#deps.offscreen?.closeDocument();
    } catch {
      // ignore
    }
    await this.#detachDebugger(session.attach_trace ? session.tab_id : undefined);
    await this.#stopActionTrace(session.tab_id);
    try {
      await this.mediaStore.delete(session.media_key ?? session.recording_id);
    } catch {
      // ignore
    }
    await persistRecordingSession(null, this.#sessionStore());
    await this.#releasePermissions();
    this.#activeTrace = null;
    this.#pendingVideoTrace = null;
    this.#stopInFlight = false;
    return this.#setStatus({
      state: "idle",
      kind: null,
      recording_id: null,
      tab_id: null,
      started_at: null,
      elapsed_ms: 0,
      warnings: [],
      error: null,
      draft_id: null,
      debugger_active: false,
      max_duration_ms: null,
      trace_entries: { console: 0, network: 0, actions: 0 },
    });
  }

  async handleTabClosed(tabId: number): Promise<RecordingStatus> {
    const session = await this.#activeSession();
    if (session && session.tab_id === tabId) {
      return this.cancelRecording();
    }
    const active = this.#activeTrace;
    if (active && active.tabId === tabId) {
      return this.cancelRecording();
    }
    return this.getStatus();
  }

  async handleTabNavigation(tabId: number, url?: string): Promise<RecordingStatus> {
    const session = await this.#activeSession();
    if (!session || session.tab_id !== tabId) return this.getStatus();
    // Same-document/hash changes do not cancel; top-level navigations do.
    if (typeof url === "string" && url === session.url) return this.getStatus();
    return this.cancelRecording();
  }

  async handlePanelClosed(): Promise<RecordingStatus> {
    const session = await this.#activeSession();
    if (!session) return this.getStatus();
    return this.cancelRecording();
  }

  async deleteRecordingDraft(id: string): Promise<{ active_id: string | null }> {
    const store = await deleteRecordingItem(id, this.#deps.storage);
    try {
      await this.mediaStore.delete(id);
    } catch {
      // ignore
    }
    return { active_id: store.active_id };
  }

  async recover(): Promise<RecordingStatus> {
    const session = await loadRecordingSession(this.#sessionStore());
    if (!session) {
      const stored = await loadRecordingStatus(this.#deps.storage);
      this.#status = stored;
      this.#statusReady = true;
      if (stored.state === "recording" || stored.state === "processing") {
        return this.#setError(
          "recording_interrupted",
          "Recording was interrupted before it could be saved.",
          stored.kind,
        );
      }
      return stored;
    }
    if (session.kind === "video" && this.#deps.offscreen) {
      let hasDocument = false;
      try {
        hasDocument = await this.#deps.offscreen.hasDocument();
      } catch {
        hasDocument = false;
      }
      if (hasDocument) {
        this.#activeTrace = null;
        if (session.attach_trace) {
          await this.#detachDebugger(session.tab_id);
          await this.#stopActionTrace(session.tab_id);
        }
        this.#statusReady = false;
        const current = await this.#loadStatus();
        return this.#setStatus({
          state: "recording",
          kind: "video",
          recording_id: session.recording_id,
          tab_id: session.tab_id,
          started_at: session.started_at,
          elapsed_ms: Math.max(0, this.#now() - session.started_at),
          warnings: [...current.warnings, "service_worker_recovered"].slice(0, 10),
          error: null,
          draft_id: null,
          debugger_active: false,
          max_duration_ms: this.#config().maxDurationMs,
          trace_entries: { console: 0, network: 0, actions: 0 },
        });
      }
    }
    await this.#abortActive(
      session,
      "recording_interrupted",
      "Recording was interrupted before it could be saved.",
    );
    return this.getStatus();
  }

  /** Test/debug helper: read current persisted session without exposing storage internals. */
  async activeSession(): Promise<RecordingSession | null> {
    return this.#activeSession();
  }

  get defaultConfig(): RecordingConfig {
    return { ...DEFAULT_RECORDING_CONFIG, ...this.#deps.config };
  }
}

export { RECORDING_SESSION_STORAGE_KEY, scrubTraceDocument };

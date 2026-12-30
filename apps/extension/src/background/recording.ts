/**
 * Background recording/video/trace orchestrator (P5-04).
 *
 * Chrome APIs are injected so the whole explicit-consent lifecycle is testable under Node:
 * start requires `userInitiated === true`, checks the optional `offscreen` permission,
 * obtains a tab stream id, drives the offscreen document/MediaRecorder and optionally attaches the
 * `debugger` trace collector. It enforces bounded chunk/size/duration metadata, persists scrubbed
 * recording/trace drafts in injectable storage, recovers/reconciles MV3 service-worker restarts
 * from session storage, and cleans up on stop/cancel/tab close/navigation/panel close.
 */
import { newUuidV7, type Viewport } from "@atrium/annotations";
import { MSG, isRecord } from "../lib/messages.ts";
import {
  MAX_VIDEO_BYTES,
  RECORDING_SESSION_STORAGE_KEY,
  base64ToBytes,
  loadRecordingSession,
  loadRecordingStore,
  getRecordingItem,
  recordingStoreFull,
  recordingItemBlob,
  recordingTimelineWarning,
  validFrameGap,
  idleRecordingStatus,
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
import { serializedStorageWrite } from "../lib/storage-writer.ts";
import type { StorageAreaLike } from "../lib/storage.ts";
import {
  DEFAULT_RECORDING_CONFIG,
  RECORDING_PROBE,
  TRANSFER_BYTES,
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
  hasRecordingPanel?(): Promise<boolean>;
  getTab?(tabId: number): Promise<RecordingTab>;
  readViewport?(tabId: number): Promise<Viewport>;
  now?: () => number;
  newId?: () => string;
  config?: Partial<RecordingConfig>;
  traceLimits?: Partial<TraceLimits>;
}

export interface StartRecordingInput extends StartTraceInput {
  attachTrace?: boolean;
}

export interface StartTraceInput {
  tab?: RecordingTab;
  tabId?: number;
  viewport?: Viewport;
  userInitiated?: boolean;
  verifyTarget?(): Promise<void>;
}

interface ActiveTrace {
  recordingId: string;
  tabId: number;
  collector: TraceCollector;
  attached: boolean;
}

const OPTIONAL_RECORDING_PERMISSIONS = ["offscreen"] as const;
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

// Start, Stop and ownership probes reply synchronously in the offscreen
// document. Encoding, storage and inspection all run on separate channels.
async function controlReply<T>(request: Promise<T>): Promise<T> {
  let timeout: ReturnType<typeof setTimeout>;
  const deadline = new Promise<never>((_, reject) => {
    timeout = setTimeout(() => reject(new Error("Recording control timed out.")), 5_000);
  });
  try {
    return await Promise.race([request, deadline]);
  } finally {
    clearTimeout(timeout!);
  }
}

export class RecordingManager {
  readonly mediaStore: RecordingMediaStore;
  readonly #deps: RecordingDeps;
  #statusReady = false;
  #status: RecordingStatus;
  #activeTrace: ActiveTrace | null = null;
  #pendingVideoTrace: TraceDocument | null = null;
  #stopInFlight = false;
  // A pending Stop and a confirmed release of the track are distinct.
  #captureStoppedId: string | null = null;
  #suppressDetach = false;
  #tail = Promise.resolve();
  #liveId: string | null = null;
  #retiredId: string | null = null;

  // Order lifecycle transitions, including recovery and the final dataavailable event. Never
  // await a start/stop response inside this queue: the bridge may call back into the manager.
  #transition<T>(action: () => Promise<T>): Promise<T> {
    const result = this.#tail.then(action);
    this.#tail = result.then(() => {}, () => {});
    return result;
  }

  // Start checks capacity before it awaits Chrome. Hold the same turn through
  // the import's storage commit, in the same lock order as finalization.
  withRecordingReservation<T>(
    action: (active: Pick<RecordingSession, "recording_id" | "kind"> | null) => Promise<T>,
  ): Promise<T> {
    return this.#transition(async () => {
      const active = await this.#activeSession();
      return action(active && { recording_id: active.recording_id, kind: active.kind });
    });
  }

  async #checkCapacity(kind: "video" | "trace"): Promise<void> {
    if (recordingStoreFull(await loadRecordingStore(this.#deps.storage), kind)) {
      throw new RecordingError("draft_limit_reached", `Local ${kind} draft limit reached. Upload or delete a draft first.`, { status: 409 });
    }
  }

  async #command(session: RecordingSession, message: Record<string, unknown>, code: string): Promise<void> {
    let replied = false;
    try {
      if (!this.#deps.offscreen) throw new Error("Recording is unavailable.");
      const response = await controlReply(this.#deps.offscreen.send(message));
      replied = true;
      if (!isRecord(response) || response.ok !== true) throw new Error("Offscreen command failed.");
      if (message.type === MSG.offscreenRecordingStop) {
        if (response.captureStopped !== true) throw new Error("Could not confirm recording stop.");
        if (this.#liveId === session.recording_id) this.#captureStoppedId = session.recording_id;
      }
    } catch (error) {
      return this.#transition(async () => {
        const active = await this.#activeSession();
        if (active?.recording_id !== session.recording_id) return;
        // A separate stopping event may already have confirmed release.
        // A negative reply is still fatal, even if the event came first.
        if (!replied && message.type === MSG.offscreenRecordingStop && this.#captureStoppedId === active.recording_id) return;
        // More chunks may have committed while we waited for the reply.
        await this.#abortActive(active, code, errorMessage(error));
        throw new RecordingError(code, errorMessage(error), { status: 500 });
      });
    }
  }

  constructor(deps: RecordingDeps) {
    this.#deps = deps;
    this.mediaStore = deps.mediaStore;
    this.#status = normalizeRecordingStatus(null);
    deps.debugger?.onEvent((source, method, params) => {
      this.handleDebuggerEvent(source, method, params);
    });
    deps.debugger?.onDetach((source, reason) => {
      void this.handleDebuggerDetach(source, reason).catch(() => {});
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
    const status = await this.#loadStatus();
    const active = this.#activeTrace;
    // Snapshot on demand instead of serializing and persisting the trace on every CDP event.
    if (active && status.state === "recording" && active.recordingId === status.recording_id) {
      status.trace_entries = this.#traceCounts(active.collector);
      status.elapsed_ms = active.collector.elapsedMs();
    }
    return { ...status, warnings: [...status.warnings], trace_entries: { ...status.trace_entries } };
  }

  async #setStatus(patch: Partial<RecordingStatus>): Promise<RecordingStatus> {
    // Keep an already-loaded status current in this turn, even if an
    // offscreen reply arrives before the storage write completes.
    const current = this.#statusReady ? this.#status : await this.#loadStatus();
    const next = normalizeRecordingStatus({ ...current, ...patch });
    this.#status = next;
    this.#statusReady = true;
    await persistRecordingStatus(next, this.#deps.storage);
    return this.#status;
  }

  async #setError(code: string, message: string, kind: "video" | "trace" | null = null): Promise<RecordingStatus> {
    const current = await this.#loadStatus();
    return this.#setStatus({
      state: "error",
      kind: kind ?? current.kind,
      recording_id: null,
      draft_id: null,
      tab_id: null,
      started_at: null,
      debugger_active: false,
      error: { code, message: redactSecrets(message) },
      warnings: current.warnings,
    });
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
        "Recording permission was not granted.",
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

  async #activeSession(expectedId?: string): Promise<RecordingSession | null> {
    const session = await loadRecordingSession(this.#sessionStore());
    // Failed removal must never let a late cancel/error delete an already committed video.
    const active = session?.recording_id === this.#retiredId ? null : session;
    if (expectedId !== undefined && active?.recording_id !== expectedId) {
      throw new RecordingError("recording_changed", "Check the current recording before trying again.", { status: 409 });
    }
    return active;
  }

  async #hasPanel(): Promise<boolean> {
    if (!this.#deps.hasRecordingPanel) return true;
    try {
      return await this.#deps.hasRecordingPanel();
    } catch {
      return false;
    }
  }

  async #verifyTarget(input: StartTraceInput): Promise<void> {
    await input.verifyTarget?.();
    if (!await this.#hasPanel()) {
      throw new RecordingError("consent_required", "Confirm the current tab again.", { status: 422 });
    }
  }

  async startRecording(input: StartRecordingInput): Promise<RecordingStatus> {
    const { reply } = await this.#transition(() => this.#startRecording(input));
    await reply;
    return this.getStatus();
  }

  async #startRecording(input: StartRecordingInput) {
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
    await this.#checkCapacity("video");
    await this.#requestRecordingPermissions();
    const config = this.#config();
    const recordingId = this.#newId();
    const viewport = await this.#viewportFor(tab.id, input.viewport);
    let streamId: string;
    try {
      await this.#deps.offscreen.ensureDocument();
      await this.#verifyTarget(input);
      streamId = await this.#deps.tabCapture.getMediaStreamId(tab.id);
      if (typeof streamId !== "string" || !streamId) throw new Error("No stream id returned.");
    } catch (error) {
      try {
        await this.#deps.offscreen.closeDocument();
      } catch {
        // ignore
      }
      await this.#releasePermissions();
      if (error instanceof RecordingError) throw error;
      throw new RecordingError(
        "tab_capture_unavailable",
        `Could not start tab capture: ${errorMessage(error)}`,
        { status: 422 },
      );
    }
    if (input.attachTrace === true) {
      try {
        await this.#verifyTarget(input);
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
      this.#stopInFlight = false;
      this.#pendingVideoTrace = null;
      await this.#setStatus({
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
    } catch (error) {
      await this.#abortActive(session, "recording_unavailable", errorMessage(error));
      throw new RecordingError("recording_unavailable", "Recording could not start.", { status: 422 });
    }
    this.#liveId = recordingId;
    return { reply: this.#command(session, {
      type: MSG.offscreenRecordingStart, recordingId, tabId: tab.id, streamId, config,
    }, "recording_unavailable") };
  }

  startTrace(input: StartTraceInput): Promise<RecordingStatus> {
    return this.#transition(() => this.#startTrace(input));
  }

  async #startTrace(input: StartTraceInput): Promise<RecordingStatus> {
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
    await this.#checkCapacity("trace");
    const viewport = await this.#viewportFor(tab.id, input.viewport);
    const recordingId = this.#newId();
    await this.#verifyTarget(input);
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
    try {
      this.#liveId = recordingId;
      await persistRecordingSession(session, this.#sessionStore());
      this.#pendingVideoTrace = null;
      return await this.#setStatus({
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
    } catch (error) {
      await this.#abortActive(session, "trace_unavailable", errorMessage(error));
      throw new RecordingError("trace_unavailable", "Trace could not start.", { status: 422 });
    }
  }

  #traceCounts(collector: TraceCollector): { console: number; network: number; actions: number } {
    const snapshot = collector.snapshot();
    return {
      console: snapshot.summary.console_count,
      network: snapshot.summary.network_count,
      actions: snapshot.summary.action_count,
    };
  }

  handleDebuggerEvent(source: { tabId?: number }, method: string, params?: unknown): void {
    const active = this.#activeTrace;
    if (!active || source?.tabId !== active.tabId) return;
    active.collector.ingestDebuggerEvent(method, params, active.collector.elapsedMs());
  }

  handleActionMessage(raw: unknown, tabId?: number): void {
    const active = this.#activeTrace;
    if (!active) return;
    if (tabId !== active.tabId) return;
    const sanitized = sanitizeActionMessage(raw);
    if (!sanitized) return;
    active.collector.addAction(
      sanitized.kind,
      sanitized.kind === "key" ? undefined : sanitized.target,
      active.collector.elapsedMs(),
    );
  }

  async handleDebuggerDetach(source: { tabId?: number }, reason: string): Promise<void> {
    if (this.#suppressDetach) return;
    return this.#transition(() => this.#debuggerDetached(source, reason));
  }

  async #debuggerDetached(source: { tabId?: number }, reason: string): Promise<void> {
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
    await this.#stopActionTrace(session.tab_id);
    const current = await this.#loadStatus();
    const warnings = [...current.warnings, `debugger_detached:${reason}`].slice(0, 10);
    await this.#setStatus({ debugger_active: false, warnings });
  }

  async stopRecording(expectedId?: string): Promise<RecordingStatus> {
    const { reply } = await this.#transition(() => this.#stopRecording(true, expectedId));
    return reply;
  }

  async #stopRecording(notifyDocument: boolean, expectedId?: string) {
    const session = await this.#activeSession(expectedId);
    if (!session) {
      throw new RecordingError("not_recording", "No recording is active.", { status: 409 });
    }
    if (session.kind === "trace") return { reply: await this.#stopTrace() };
    if (this.#stopInFlight) return { reply: await this.getStatus() };
    const current = await this.#loadStatus();
    if (current.state !== "recording" && current.state !== "processing") {
      throw new RecordingError("not_recording", "No recording is active.", { status: 409 });
    }
    this.#stopInFlight = true;
    const elapsed = Math.max(0, this.#now() - session.started_at);
    // Send Stop first. Either tracing bridge or storage can be slow. The
    // offscreen document can call back into this same queue before replying.
    const command = notifyDocument ? this.#command(session, {
      type: MSG.offscreenRecordingStop, recordingId: session.recording_id,
    }, "recording_stop_failed") : undefined;
    const active = this.#activeTrace;
    if (active && active.recordingId === session.recording_id && active.attached) {
      const snapshot = active.collector.snapshot();
      this.#pendingVideoTrace = snapshot.document;
    }
    const cleanup = Promise.all([this.#detachDebugger(), this.#stopActionTrace(session.tab_id)]);
    try {
      await this.#setStatus({
        state: "processing", kind: "video", recording_id: session.recording_id,
        elapsed_ms: elapsed, debugger_active: false,
      });
    } catch (error) {
      await cleanup;
      await this.#abortActive(session, "recording_stop_failed", errorMessage(error));
      return { reply: await this.getStatus() };
    }
    await cleanup;
    return { reply: command ? command.then(() => this.getStatus()) : await this.getStatus() };
  }

  stopTrace(expectedId?: string): Promise<RecordingStatus> {
    return this.#transition(() => this.#stopTrace(expectedId));
  }

  async #stopTrace(expectedId?: string): Promise<RecordingStatus> {
    const session = await this.#activeSession(expectedId);
    if (!session || session.kind !== "trace") {
      throw new RecordingError("not_recording", "No trace capture is active.", { status: 409 });
    }
    const active = this.#activeTrace;
    if (!active || active.recordingId !== session.recording_id) {
      await this.#abortActive(session, "trace_unavailable", "The active trace collector is unavailable.");
      throw new RecordingError("trace_unavailable", "The active trace collector is unavailable.", { status: 409 });
    }
    return this.#finalizeTraceFromCollector(active.collector, []);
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
      await serializedStorageWrite(this.#deps.storage, () =>
        saveRecordingItem(valid, { activate: true }, this.#deps.storage));
    } catch (error) {
      await this.#abortActive(session, "trace_finalize_failed", errorMessage(error));
      return this.getStatus();
    }
    await this.#release(session, false);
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

  handleOffscreenMessage(raw: unknown): Promise<RecordingStatus> {
    return this.#transition(() => this.#offscreenMessage(raw));
  }

  async #offscreenMessage(raw: unknown): Promise<RecordingStatus> {
    if (!isRecord(raw) || typeof raw.type !== "string") {
      throw new RecordingError("malformed_request", "Malformed recording event.", { status: 400 });
    }
    const session = await this.#activeSession();
    const recordingId = typeof raw.recordingId === "string" ? raw.recordingId : null;
    if (!session || session.kind !== "video" || recordingId !== session.recording_id) {
      throw new RecordingError("not_recording", "No matching recording is active.", { status: 409 });
    }
    if (raw.type === MSG.recordingChunk) {
      try {
        return await this.#handleChunk(session, raw);
      } catch (error) {
        // Chromium may leave the quota exception's message empty. Never persist
        // browser diagnostics or infer quota from the text of another error.
        if (error instanceof DOMException && error.name === "QuotaExceededError") {
          await this.#abortActive(session, "recording_quota_exceeded", "Recording storage quota exceeded.");
        } else {
          await this.#abortActive(session, "recording_chunk_failed", "Recording chunk failed.");
        }
        return this.getStatus();
      }
    }
    if (raw.type === MSG.recordingWarningEvent) {
      const current = await this.#loadStatus();
      if (current.warnings.length >= 10) return this.getStatus();
      const detail = redactSecrets(typeof raw.detail === "string" ? raw.detail : "Recording warning.").slice(0, 200);
      const code = typeof raw.code === "string" ? raw.code.slice(0, 64) : "warning";
      const warnings = [...current.warnings, `${code}:${detail}`].slice(0, 10);
      return this.#setStatus({
        warnings,
        elapsed_ms: Math.max(0, this.#now() - session.started_at),
      });
    }
    if (raw.type === MSG.recordingStateEvent) {
      // The duration timer runs in the document. Freeze and detach tracing at
      // stop, before the final transfers and local decoder can hold us up.
      if (raw.state === "stopping") {
        if (raw.captureStopped !== true) {
          await this.#abortActive(session, "recording_stop_failed", "Could not confirm recording stop.");
          return this.getStatus();
        }
        this.#captureStoppedId = session.recording_id;
        return (await this.#stopRecording(false)).reply;
      }
      return this.getStatus();
    }
    if (raw.type === MSG.recordingErrorEvent) {
      const code = typeof raw.code === "string" && /^[a-z0-9_]{1,64}$/.test(raw.code) ? raw.code : "recording_failed";
      const message = redactSecrets(typeof raw.message === "string" ? raw.message : "Recording failed.").slice(0, 500);
      await this.#abortActive(session, code, message);
      return this.getStatus();
    }
    if (raw.type === MSG.recordingCompleteEvent) {
      // Processing starts when Stop is requested. Only the matching document
      // can confirm that it has released its track (reply, event or probe).
      if (this.#captureStoppedId !== session.recording_id) {
        await this.#abortActive(session, "recording_stop_failed", "Could not confirm recording stop.");
        return this.getStatus();
      }
      return this.#finalizeVideoFromOffscreen(session, raw);
    }
    throw new RecordingError("unknown_message", "Unknown recording event.", { status: 400 });
  }

  async #handleChunk(session: RecordingSession, raw: Record<string, unknown>): Promise<RecordingStatus> {
    const data = typeof raw.data_base64 === "string" ? raw.data_base64 : "";
    const config = this.#config();
    const remaining = config.maxSizeBytes - session.bytes_received;
    if (data.length > 4 * Math.ceil(Math.min(remaining, TRANSFER_BYTES) / 3)) {
      await this.#abortActive(session, "recording_too_large", "Recording exceeded the size cap.");
      return this.getStatus();
    }
    if (!data || (raw.seq !== undefined && raw.seq !== session.chunks + 1) ||
        session.chunks >= Math.ceil(config.maxDurationMs / config.timesliceMs) + Math.ceil(config.maxSizeBytes / TRANSFER_BYTES) + 2 ||
        (raw.mime !== undefined && (typeof raw.mime !== "string" || !/^video\/(webm|mp4)(;|$)/i.test(raw.mime)))) {
      throw new Error("Invalid or out-of-order recording chunk.");
    }
    const bytes = base64ToBytes(data);
    if (bytes.length > remaining || bytes.length > TRANSFER_BYTES) {
      await this.#abortActive(session, "recording_too_large", "Recording exceeded the size cap.");
      return this.getStatus();
    }
    if (!bytes.length || (raw.size_bytes !== undefined && raw.size_bytes !== bytes.length)) {
      throw new Error("Invalid recording chunk size.");
    }
    const mime = normalizeContainerMime(typeof raw.mime === "string" ? raw.mime : "video/webm");
    const key = session.recording_id;
    const revision = newUuidV7();
    const total = await this.mediaStore.appendChunk(key, new Blob([bytes.slice()], { type: mime }), {
      expectedRevision: session.media_revision ?? null, revision,
    });
    // The local session object also drives cleanup on a failed session or
    // status write. Once the append commits, only this revision is ours.
    session.media_revision = revision;
    if (total !== session.bytes_received + bytes.length) throw new Error("Incomplete recording data.");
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
    const { width, height, duration_ms: elapsedMs, playback_ms: playbackMs, frame_gap: gap } = raw;
    const limit = Math.min(config.maxDurationMs, Math.floor(config.maxFrameCount * 1000 / config.fps));
    const inRange = (ms: unknown): ms is number =>
      typeof ms === "number" && Number.isInteger(ms) && ms > 0 && ms <= limit;
    if (
      typeof raw.mime !== "string" || !/^video\/(webm|mp4)(;|$)/i.test(raw.mime) ||
      (raw.recording_id !== undefined && raw.recording_id !== session.recording_id) ||
      raw.chunks !== session.chunks ||
      raw.size_bytes !== session.bytes_received ||
      raw.truncated !== false ||
      (raw.stop_reason !== "user" && raw.stop_reason !== "duration_cap") ||
      "fps" in raw || "frame_count" in raw ||
      typeof width !== "number" || !Number.isInteger(width) || width <= 0 || width > config.maxWidth ||
      typeof height !== "number" || !Number.isInteger(height) || height <= 0 || height > config.maxHeight ||
      !inRange(elapsedMs) || (playbackMs !== null && !inRange(playbackMs)) ||
      (gap !== undefined && (mime !== "video/webm" || !validFrameGap(gap, playbackMs))) ||
      (session.chunks > 0 && (!session.media_revision || session.media_revision !== raw.media_revision))
    ) {
      await this.#abortActive(session, "recording_invalid_metadata", "The recorder returned invalid video metadata.");
      return this.getStatus();
    }
    const mediaKey = session.recording_id;
    let blob: Blob | null = null;
    try {
      blob = await this.mediaStore.get(mediaKey);
    } catch {
      blob = null;
    }
    if (!session.chunks || !session.media_revision || !blob || blob.size <= 0) {
      await this.#abortActive(session, "recording_empty", "The recording did not contain any video data.");
      return this.getStatus();
    }
    if (blob.size > config.maxSizeBytes || blob.size > MAX_VIDEO_BYTES) {
      await this.#abortActive(session, "recording_too_large", "Recording exceeded the size cap.");
      return this.getStatus();
    }
    if (blob.size !== session.bytes_received || blob.type.split(";")[0] !== mime) {
      await this.#abortActive(session, "recording_invalid_metadata", "Recording size or type does not match.");
      return this.getStatus();
    }
    const traceSnapshot =
      this.#pendingVideoTrace ?? (this.#activeTrace?.collector.snapshot().document ?? null);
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
        duration_ms: playbackMs ?? elapsedMs,
      },
      media_revision: session.media_revision,
      capture_elapsed_ms: elapsedMs,
      ...(playbackMs === null && { timeline_estimated: true }),
      ...(gap && { frame_gap: gap }),
      annotations: [],
      summary: "",
      upload_state: "local",
      ...(traceSnapshot ? { trace: traceSnapshot } : {}),
    };
    try {
      const valid = validateRecordingDraft(draft);
      await serializedStorageWrite(this.#deps.storage, async () => {
        // The decoder saw this exact IndexedDB revision. Size alone cannot
        // distinguish a replacement written while the worker was suspended.
        if (await this.mediaStore.revision(mediaKey) !== session.media_revision) {
          throw new Error("Recording media revision changed.");
        }
        await saveRecordingItem(valid, { activate: true }, this.#deps.storage);
      });
    } catch {
      await this.#abortActive(session, "recording_finalize_failed", "Could not save this recording.");
      return this.getStatus();
    }
    const current = await this.#loadStatus();
    const extraWarnings = Array.isArray(raw.warnings)
      ? raw.warnings.slice(0, 10)
          .filter((entry): entry is Record<string, unknown> => isRecord(entry))
          .map((entry) => `${String(entry.code ?? "warning")}:${String(entry.detail ?? "")}`)
      : [];
    await this.#release(session, false);
    const timing = recordingTimelineWarning(draft);
    const warnings = [...new Set([...(timing ? [timing] : []), ...current.warnings, ...extraWarnings])].slice(0, 10);
    return this.#setStatus({
      state: "ready",
      kind: "video",
      recording_id: session.recording_id,
      draft_id: session.recording_id,
      tab_id: null,
      started_at: null,
      elapsed_ms: elapsedMs,
      warnings,
      error: null,
      debugger_active: false,
    });
  }

  async #release(session: RecordingSession, discard: boolean): Promise<void> {
    this.#liveId = null;
    this.#captureStoppedId = null;
    this.#retiredId = session.recording_id;
    this.#pendingVideoTrace = null;
    this.#stopInFlight = false;
    if (session.kind === "video") {
      if (discard) {
        try {
          void this.#deps.offscreen?.send({ type: MSG.offscreenRecordingCancel,
            recordingId: session.recording_id }).catch(() => {});
        } catch { /* still close the document */ }
      }
      await this.#deps.offscreen?.closeDocument().catch(() => {});
      await this.#releasePermissions();
      if (discard && session.media_revision) {
        await this.mediaStore.delete(session.recording_id, session.media_revision).catch(() => {});
      }
    }
    await this.#detachDebugger(session.attach_trace && (discard || this.#status.debugger_active) ? session.tab_id : undefined);
    await this.#stopActionTrace(session.tab_id);
    try {
      await persistRecordingSession(null, this.#sessionStore());
    } catch {
      // A stale session is reconciled against committed drafts on the next worker startup.
      this.#status.warnings = ["session_cleanup_failed", ...this.#status.warnings].slice(0, 10);
    }
  }

  async #abortActive(session: RecordingSession, code: string, message: string): Promise<void> {
    try {
      await this.#release(session, true);
    } finally {
      await this.#setError(code, redactSecrets(message).slice(0, 500), session.kind);
    }
  }

  cancelRecording(expectedId?: string): Promise<RecordingStatus> {
    return this.#transition(async () => {
      const session = await this.#activeSession(expectedId);
      if (!session) return this.getStatus();
      return this.#cancel(session);
    });
  }

  async #cancel(session: RecordingSession): Promise<RecordingStatus> {
    await this.#release(session, true);
    return this.#setStatus(idleRecordingStatus());
  }

  handleTabClosed(tabId: number): Promise<RecordingStatus> {
    return this.handleTabNavigation(tabId);
  }

  #onContextLoss(session: RecordingSession): Promise<RecordingStatus> {
    if (session.kind === "video" && this.#captureStoppedId === session.recording_id &&
        this.#stopInFlight && !this.#activeTrace) return this.getStatus();
    return this.#cancel(session);
  }

  handleTabNavigation(tabId: number, url?: string, loading?: boolean): Promise<RecordingStatus> {
    return this.#transition(async () => {
      const session = await this.#activeSession();
      if (!session || session.tab_id !== tabId) return this.getStatus();
      // URL-only events include returning to the original fragment. Loading always
      // invalidates a live capture, even if the current fragment differs from the initial one.
      if (!loading && url && (loading === false || url !== session.url) &&
          url.split("#")[0] === session.url.split("#")[0]) return this.getStatus();
      return this.#onContextLoss(session);
    });
  }

  handlePanelClosed(): Promise<RecordingStatus> {
    return this.#transition(async () => {
      const session = await this.#activeSession();
      if (session?.kind !== "video") await this.#releasePermissions();
      return session ? this.#onContextLoss(session) : this.getStatus();
    });
  }

  // The permission belongs to the whole extension. A cancelled review in a
  // second panel must not remove it underneath another panel's active stream.
  releaseUnusedPermission(): Promise<void> {
    return this.#transition(async () => {
      if ((await this.#activeSession())?.kind !== "video") await this.#releasePermissions();
    });
  }

  recover(): Promise<RecordingStatus> {
    return this.#transition(() => this.#recover());
  }

  async #recover(): Promise<RecordingStatus> {
    const session = await loadRecordingSession(this.#sessionStore());
    if (session && this.#liveId === session.recording_id) return this.getStatus();
    const stored = await loadRecordingStatus(this.#deps.storage);
    this.#status = stored;
    this.#statusReady = true;
    // Commit may have succeeded immediately before worker shutdown or session cleanup failed.
    const id = session?.recording_id ?? stored.recording_id;
    if (id && (session || stored.state === "processing" || stored.state === "recording")) {
      const saved = getRecordingItem(await loadRecordingStore(this.#deps.storage), id);
      if (saved && saved.kind === (session?.kind ?? stored.kind)) {
        if (session) await this.#release(session, false);
        if (saved.kind === "video" && !await recordingItemBlob(saved, this.mediaStore).catch(() => null)) {
          return this.#setError("recording_media_missing", "The saved video is missing or incomplete.", "video");
        }
        const timing = saved.kind === "video" ? recordingTimelineWarning(saved) : null;
        return this.#setStatus({ ...idleRecordingStatus(), state: "ready", kind: saved.kind,
          draft_id: id, recording_id: id, warnings: timing ? [timing] : [],
          elapsed_ms: saved.kind === "video" ? saved.capture_elapsed_ms ?? saved.media.duration_ms : stored.elapsed_ms });
      }
    }
    if (!session) {
      if (stored.state === "recording" || stored.state === "processing") {
        if (stored.tab_id !== null) {
          if (stored.debugger_active) await this.#detachDebugger(stored.tab_id);
          await this.#stopActionTrace(stored.tab_id);
        }
        if (stored.kind === "video") {
          await this.#deps.offscreen?.closeDocument().catch(() => {});
          await this.#releasePermissions();
          // A stale status without the session cannot prove ownership of
          // the current media revision. Never delete bytes by ID alone.
        }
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
      let captureStopped = false;
      try {
        if (await controlReply(this.#deps.offscreen.hasDocument())) {
          const response = await controlReply(this.#deps.offscreen.send({
            type: RECORDING_PROBE, recordingId: session.recording_id,
          }));
          hasDocument = isRecord(response) && response.ok === true;
          captureStopped = isRecord(response) && response.captureStopped === true;
        }
      } catch {
        hasDocument = false;
      }
      // The worker can exit after persisting "processing" but before the
      // recorder receives Stop. Never keep sharing or publish later frames.
      const stopRequested = stored.state === "processing" && stored.recording_id === session.recording_id;
      if (hasDocument && (!stopRequested || captureStopped)) {
        if (!captureStopped && !await this.#hasPanel()) return this.#cancel(session);
        this.#activeTrace = null;
        if (session.attach_trace) {
          await this.#detachDebugger(session.tab_id);
          await this.#stopActionTrace(session.tab_id);
        }
        this.#liveId = session.recording_id;
        const current = stored;
        this.#captureStoppedId = captureStopped ? session.recording_id : null;
        this.#stopInFlight = captureStopped;
        return this.#setStatus({
          state: this.#stopInFlight ? "processing" : "recording",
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

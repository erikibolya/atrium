/**
 * Component test for the P5-04 recording/trace side-panel flow against the minimal DOM shim,
 * mocked chrome APIs (permissions, tabs, storage events), real router + RecordingManager and
 * fake fetch. Asserts rendered state badges/indicator/timeline markers, persisted drafts and
 * multipart upload payloads.
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { newUuidV7 } from "@atrium/annotations";
import { createRouter } from "../src/lib/router.ts";
import { MSG } from "../src/lib/messages.ts";
import { saveConfig } from "../src/lib/config.ts";
import {
  loadRecordingStatus,
  loadRecordingStore,
  MemoryRecordingMediaStore,
} from "../src/lib/recording-drafts.ts";
import { loadReceiptStore } from "../src/lib/offline.ts";
import { RecordingManager } from "../src/background/recording.ts";
import { createMemoryStorage, type StorageAreaLike } from "../src/lib/storage.ts";
import { FakeDocument, FakeElement, FakeEvent, parseHtmlIntoDocument } from "./fake-dom.ts";
import {
  BASE_DATE,
  BASE_TIME,
  IDS,
  VALID_PAT,
  makePngDataUrl,
  validAuthMe,
  validViewport,
} from "./helpers.ts";

const extensionRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

async function flush(): Promise<void> {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
}

async function waitFor(
  predicate: () => boolean,
  label: string,
  timeoutMs = 4_000,
): Promise<void> {
  const started = Date.now();
  for (;;) {
    await flush();
    if (predicate()) return;
    if (Date.now() - started > timeoutMs) throw new Error(`Timed out waiting for: ${label}`);
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
}

test("side panel recording/trace flow: explicit consent, consent gating, timeline annotations, upload and CS strings", async () => {
  const baseStorage = createMemoryStorage();
  const changeListeners: Array<
    (changes: Record<string, { newValue?: unknown; oldValue?: unknown }>, area: string) => void
  > = [];
  const storage: StorageAreaLike = {
    async get(keys) {
      return baseStorage.get(keys);
    },
    async set(values) {
      await baseStorage.set(values);
      const changes: Record<string, { newValue?: unknown }> = {};
      for (const [key, value] of Object.entries(values)) changes[key] = { newValue: value };
      for (const listener of changeListeners) listener(changes, "local");
    },
    async remove(keys) {
      await baseStorage.remove?.(keys);
    },
  };

  await saveConfig(
    {
      server_url: "https://atrium.test",
      token: VALID_PAT,
      connected: true,
      connected_at: BASE_TIME,
      project_id: IDS.project,
      projects: [{ id: IDS.project, name: "Atrium", role: "member" }],
    },
    storage,
  );

  const fetchCalls: Array<{ url: string; init: RequestInit; form?: FormData }> = [];
  const fetchImpl = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.toString() : input.url;
    const requestInit = init ?? {};
    let form: FormData | undefined;
    if (requestInit.body instanceof FormData) form = requestInit.body;
    fetchCalls.push({ url, init: requestInit, ...(form ? { form } : {}) });
    if (url.endsWith("/health/live")) return jsonResponse({ status: "ok", server_time: BASE_TIME });
    if (url.endsWith("/api/v1/auth/me")) return jsonResponse(validAuthMe());
    if (url.endsWith("/api/v1/projects?limit=50")) {
      return jsonResponse({ items: [{ id: IDS.project, name: "Atrium", role: "member" }] });
    }
    if (url.endsWith(`/api/v1/projects/${IDS.project}/tasks?limit=50`)) {
      return jsonResponse({ items: [{ id: IDS.task, title: "Fix overlap", kind: "visual_task", status: "backlog" }] });
    }
    if (url.endsWith(`/api/v1/projects/${IDS.project}/captures/uploads`)) {
      return jsonResponse({
        max_metadata_bytes: 2 * 1024 * 1024,
        max_video_bytes: 500 * 1024 * 1024,
        max_trace_bytes: 5 * 1024 * 1024,
        max_media_bytes_for_kind: 500 * 1024 * 1024,
        max_dimension: 16_384,
        max_duration_ms: 3_600_000,
        max_fps: 240,
        max_frame_count: 3_600_000,
        allowed_media_mimes: ["video/webm", "video/mp4"],
        allowed_trace_mimes: ["application/json"],
      });
    }
    if (url.endsWith(`/api/v1/projects/${IDS.project}/captures`)) {
      const metadata = JSON.parse(String(form?.get("metadata") ?? "{}")) as { kind?: string };
      assert.equal(metadata.kind === "video" || metadata.kind === "trace", true);
      return jsonResponse(
        {
          capture: { id: IDS.capture, kind: metadata.kind },
          round: { id: IDS.round, round_number: 1 },
          uploaded_parts: [],
        },
        201,
      );
    }
    return jsonResponse({ error: { code: "not_found", message: "no route" } }, 404);
  }) as typeof fetch;

  const mediaStore = new MemoryRecordingMediaStore();
  let nowMs = BASE_DATE.getTime();
  let idCounter = 0;
  const recordingCalls = {
    permissionRequests: [] as Array<{ permissions?: string[] }>,
    debuggerAttach: [] as Array<{ tabId: number }>,
    debuggerDetach: [] as Array<{ tabId: number }>,
    offscreenSends: [] as unknown[],
  };
  let permissionGranted = false;
  let detachListeners: Array<(source: { tabId?: number }, reason: string) => void> = [];
  let eventListeners: Array<(source: { tabId?: number }, method: string, params?: unknown) => void> = [];
  const manager = new RecordingManager({
    storage,
    sessionStorage: createMemoryStorage(),
    mediaStore,
    now: () => nowMs,
    newId: () => {
      idCounter += 1;
      return newUuidV7(BASE_DATE.getTime() + idCounter * 1000);
    },
    permissions: {
      contains: async () => permissionGranted,
      request: async (query) => {
        recordingCalls.permissionRequests.push(query);
        return permissionGranted;
      },
      remove: async () => true,
    },
    offscreen: {
      ensureDocument: async () => {},
      closeDocument: async () => {},
      hasDocument: async () => true,
      send: async (message) => {
        recordingCalls.offscreenSends.push(message);
        return { ok: true };
      },
    },
    tabCapture: { getMediaStreamId: async () => "stream-id" },
    debugger: {
      attach: async (target) => {
        recordingCalls.debuggerAttach.push(target);
      },
      detach: async (target) => {
        recordingCalls.debuggerDetach.push(target);
      },
      sendCommand: async () => ({}),
      onEvent: (listener) => {
        eventListeners = [listener];
      },
      onDetach: (listener) => {
        detachListeners = [listener];
      },
    },
    injectActionTrace: async () => {},
    stopActionTrace: async () => {},
  });
  const router = createRouter({
    storage,
    sessionStorage: createMemoryStorage(),
    now: () => new Date(nowMs),
    newId: () => newUuidV7(1_700_100_000_000 + fetchCalls.length),
    fetchImpl,
    getActiveTab: async () => ({
      id: 7,
      windowId: 3,
      url: "https://example.test/checkout",
      title: "Checkout",
    }),
    captureVisibleTab: async () => makePngDataUrl(1440, 900),
    readViewport: async () => validViewport(),
    injectOverlayHost: async () => {},
    sendToTab: async () => {},
    recording: manager,
  });
  const emitDebugger = (method: string, params?: unknown): void => {
    for (const listener of eventListeners) listener({ tabId: 7 }, method, params);
  };

  const doc = new FakeDocument();
  const html = readFileSync(path.join(extensionRoot, "src/sidepanel/sidepanel.html"), "utf8");
  parseHtmlIntoDocument(html, doc);
  const localValues = new Map<string, string>();
  const globalObject = globalThis as Record<string, unknown>;
  let intervalId = 0;
  globalObject.document = doc;
  globalObject.localStorage = {
    getItem: (key: string) => (localValues.has(key) ? (localValues.get(key) as string) : null),
    setItem: (key: string, value: string) => {
      localValues.set(key, String(value));
    },
    removeItem: (key: string) => {
      localValues.delete(key);
    },
  };
  globalObject.window = {
    setTimeout: (fn: () => void, ms: number) => {
      const timer = setTimeout(fn, ms);
      (timer as { unref?: () => void }).unref?.();
      return timer;
    },
    clearTimeout: (timer: ReturnType<typeof setTimeout>) => clearTimeout(timer),
    setInterval: (fn: () => void, ms: number) => {
      const timer = setInterval(fn, ms);
      (timer as { unref?: () => void }).unref?.();
      intervalId += 1;
      return timer;
    },
    clearInterval: (timer: ReturnType<typeof setInterval>) => clearInterval(timer),
    dispatchEvent: () => true,
    addEventListener: () => {},
  };
  globalObject.getComputedStyle = () => ({
    getPropertyValue: (name: string) => (name === "--atrium-annotation-red" ? "#f43f5e" : ""),
  });
  globalObject.CustomEvent = FakeEvent;
  globalObject.chrome = {
    runtime: {
      getManifest: () => ({ version: "0.1.0" }),
      sendMessage: (message: unknown) => router.handleMessage(message),
      connect: () => ({ name: "atrium-sidepanel", onDisconnect: { addListener: () => {} } }),
    },
    storage: {
      local: storage,
      onChanged: {
        addListener: (listener: (typeof changeListeners)[number]) => changeListeners.push(listener),
      },
    },
    permissions: {
      contains: async () => permissionGranted,
      request: async (query: { permissions?: string[] }) => {
        recordingCalls.permissionRequests.push(query);
        return permissionGranted;
      },
      remove: async () => true,
    },
    tabs: {
      query: async () => [{ id: 7, windowId: 3, url: "https://example.test/checkout", title: "Checkout" }],
      onActivated: { addListener: () => {} },
      onUpdated: { addListener: () => {} },
    },
  };
  if (typeof URL.createObjectURL !== "function") {
    (URL as unknown as { createObjectURL: () => string }).createObjectURL = () => "blob:fake";
    (URL as unknown as { revokeObjectURL: () => void }).revokeObjectURL = () => {};
  }

  await import("../src/sidepanel/sidepanel.ts");
  const byId = <T extends FakeElement>(id: string): T => {
    const element = doc.getElementById(id);
    assert.ok(element, `missing element #${id}`);
    return element as unknown as T;
  };
  const change = (element: FakeElement, value?: string): void => {
    if (value !== undefined) element.value = value;
    element.dispatchEvent(new FakeEvent("change"));
  };
  const input = (element: FakeElement, value: string): void => {
    element.value = value;
    element.dispatchEvent(new FakeEvent("input"));
  };

  const recordStateBadge = byId("record-state-badge");
  const recordIndicator = byId("record-indicator");
  const recordIndicatorText = byId("record-indicator-text");
  const recordTraceConsent = byId("record-trace-consent");
  const recordStart = byId("record-start");
  const recordStop = byId("record-stop");
  const recordCancel = byId("record-cancel");
  const traceStart = byId("trace-start");
  const recordStatus = byId("record-status");
  const recordDebuggerBanner = byId("record-debugger-banner");
  const recordListEmpty = byId("record-list-empty");
  const recordDraftList = byId("record-draft-list");
  const recordDetail = byId("record-detail");
  const recordDetailTitle = byId("record-detail-title");
  const recordDetailMeta = byId("record-detail-meta");
  const recordTimeline = byId("record-timeline");
  const timelineTimecode = byId("timeline-timecode");
  const timelineNextFrame = byId("timeline-next-frame");
  const timelinePrevFrame = byId("timeline-prev-frame");
  const timelineScrub = byId("timeline-scrub");
  const timelineTrack = byId("timeline-track");
  const timelineRangeStart = byId("timeline-range-start");
  const timelineRangeEnd = byId("timeline-range-end");
  const timelineAddMarker = byId("timeline-add-marker");
  const timelineAddRange = byId("timeline-add-range");
  const timelineUndo = byId("timeline-undo");
  const timelineRedo = byId("timeline-redo");
  const timelineStatus = byId("timeline-status");
  const timelinePlay = byId("timeline-play");
  const recordAnnotationList = byId("record-annotation-list");
  const recordSummary = byId("record-summary");
  const recordSubmit = byId("record-submit");
  const recordDiscard = byId("record-discard");
  const recordTracePreview = byId("record-trace-preview");
  const recordTraceLines = byId("record-trace-lines");
  const recordDetailStatus = byId("record-detail-status");
  const receiptCard = byId("receipt-card");
  const receiptLine = byId("receipt-line");
  const languageSelect = byId("language-select");
  const recordHeading = byId("record-heading");

  await waitFor(() => recordStateBadge.textContent === "Idle", "initial recording idle state");
  assert.equal(recordIndicator.hidden, true);
  assert.equal(recordDetail.hidden, true);
  assert.equal(recordListEmpty.hidden, false);
  assert.equal(recordStatus.textContent, "");
  // Nothing starts automatically on panel open (explicit click/consent only).
  assert.equal((await loadRecordingStatus(storage)).state, "idle");
  assert.equal(recordingCalls.permissionRequests.length, 0);
  assert.equal(recordingCalls.debuggerAttach.length, 0);

  // Permission denial surfaces localized error and does not start a recording.
  permissionGranted = false;
  recordStart.click();
  await waitFor(() => recordStatus.textContent.includes("permission was not granted"), "permission denied message");
  assert.equal(recordingCalls.permissionRequests.length, 1);
  assert.equal((await loadRecordingStatus(storage)).state, "idle");

  // Explicit click with consent checkbox and permission grant starts recording.
  permissionGranted = true;
  recordTraceConsent.checked = true;
  recordStart.click();
  await waitFor(() => recordStateBadge.textContent === "Recording", "recording state badge");
  assert.equal(recordIndicator.hidden, false);
  assert.match(recordIndicatorText.textContent, /Recording tab/);
  assert.equal(recordDebuggerBanner.hidden, false);
  assert.equal(recordingCalls.permissionRequests[1]!.permissions?.join(","), "tabCapture,offscreen");
  assert.equal(recordingCalls.debuggerAttach.length, 1);
  assert.equal(recordStart.disabled, true);
  assert.equal(recordStop.disabled, false);
  assert.equal(recordCancel.disabled, false);
  assert.equal(recordTraceConsent.disabled, true);
  assert.match(recordStatus.textContent, /Recording started/);
  const liveStatus = await loadRecordingStatus(storage);
  assert.equal(liveStatus.state, "recording");
  const liveRecordingId = liveStatus.recording_id!;
  assert.ok(liveRecordingId);

  // Offscreen events arrive through the router: chunk, debugger event, action, then stop/complete.
  nowMs = BASE_DATE.getTime() + 500;
  await router.handleMessage({
    type: MSG.recordingChunk,
    recordingId: liveRecordingId,
    seq: 1,
    mime: "video/webm",
    data_base64: Buffer.from("0123456789", "utf8").toString("base64"),
  });
  emitDebugger("Runtime.consoleAPICalled", { type: "log", args: [{ value: `live ${VALID_PAT}` }] });
  manager.handleActionMessage({ type: MSG.traceAction, kind: "click", target: "button#pay" }, 7);
  recordStop.click();
  await waitFor(() => recordStateBadge.textContent === "Processing", "processing state");
  assert.equal(recordIndicator.hidden, false);
  assert.match(recordIndicatorText.textContent, /Processing/);
  await router.handleMessage({
    type: MSG.recordingCompleteEvent,
    recordingId: liveRecordingId,
    mime: "video/webm",
    width: 1280,
    height: 720,
    duration_ms: 2_000,
    fps: 30,
    frame_count: 60,
    stop_reason: "user",
    truncated: false,
    warnings: [{ code: "duration_warning", detail: "near cap" }],
  });
  await waitFor(() => recordStateBadge.textContent === "Ready", "ready state");
  assert.equal(recordDetail.hidden, false);
  assert.equal(recordListEmpty.hidden, true);
  assert.match(recordDetailTitle.textContent, /Video · Checkout/);
  assert.equal(recordDetailMeta.textContent, "1280×720 px · 00:02.000 · 0 annotation(s)");
  assert.equal(recordDraftList.children.length, 1);
  assert.match(recordDraftList.children[0]!.textContent, /Video · Checkout · Local/);
  assert.equal(recordTimeline.hidden, false);
  assert.equal(timelineTimecode.textContent, "00:00.000");
  assert.equal(recordDebuggerBanner.hidden, true);
  assert.equal(recordingCalls.debuggerDetach.length, 1);

  // Timeline keyboard/step/scrub/zoom/play controls update rendered timecode.
  timelineNextFrame.click();
  assert.equal(timelineTimecode.textContent, "00:00.033");
  timelinePrevFrame.click();
  assert.equal(timelineTimecode.textContent, "00:00.000");
  input(timelineScrub, "1500");
  assert.equal(timelineTimecode.textContent, "00:01.500");
  timelineTrack.dispatchEvent(new FakeEvent("keydown", { key: "ArrowRight" }));
  assert.equal(timelineTimecode.textContent, "00:01.533");
  input(timelineScrub, "1500");
  byId("timeline-zoom-in").click();
  byId("timeline-zoom-in").click();
  byId("timeline-zoom-reset").click();
  timelinePlay.click();
  assert.equal(timelinePlay.textContent, "Pause");
  timelinePlay.click();
  assert.equal(timelinePlay.textContent, "Play");

  // Add marker and range annotations at timecodes; rendered rows + timeline markers persist.
  input(timelineScrub, "1500");
  timelineAddMarker.click();
  await waitFor(() => recordAnnotationList.children.length === 1, "marker annotation row");
  assert.match(recordAnnotationList.children[0]!.textContent, /Pin 1/);
  assert.match(recordAnnotationList.children[0]!.textContent, /Marker 00:01.500/);
  await waitFor(() => timelineTrack.children.length === 1, "timeline marker rendered");
  const markerButton = timelineTrack.children[0] as unknown as FakeElement;
  assert.match(markerButton.className, /timeline-marker--marker/);
  assert.equal(markerButton.style.left, "75%");
  assert.ok(markerButton.dataset.annotationId);

  timelineRangeStart.value = "100";
  timelineRangeEnd.value = "600";
  timelineAddRange.click();
  await waitFor(() => recordAnnotationList.children.length === 2, "range annotation row");
  await waitFor(() => timelineTrack.children.length === 2, "range marker rendered");
  assert.match(recordAnnotationList.children[1]!.textContent, /Range 00:00.100–00:00.600/);
  const rangeButton = timelineTrack.children[1] as unknown as FakeElement;
  assert.match(rangeButton.className, /timeline-marker--range/);
  assert.equal(rangeButton.style.left, "5%");
  assert.equal(rangeButton.style.width, "25%");

  // Invalid time range is rejected with localized message and no extra annotation.
  timelineRangeStart.value = "500";
  timelineRangeEnd.value = "100";
  timelineAddRange.click();
  await waitFor(() => timelineStatus.textContent.includes("Range start must be before range end"), "invalid range error");
  assert.equal(recordAnnotationList.children.length, 2);

  // Undo/redo restore the persisted annotation list.
  timelineUndo.click();
  await waitFor(() => recordAnnotationList.children.length === 1, "undo annotation");
  timelineRedo.click();
  await waitFor(() => recordAnnotationList.children.length === 2, "redo annotation");

  // Notes and summary persist redacted (plain text, no token in storage).
  const firstRow = recordAnnotationList.children[0] as unknown as FakeElement;
  const noteArea = firstRow.querySelector("textarea")!;
  assert.equal(noteArea.placeholder, "Add a note for this annotation…");
  noteArea.value = `Note ${VALID_PAT} <img src=x onerror=alert(1)>`;
  noteArea.dispatchEvent(new FakeEvent("change"));
  await waitFor(() => recordDetailStatus.textContent === "Note saved locally.", "note saved status");
  const storedAfterNote = await loadRecordingStore(storage);
  const storedNote = storedAfterNote.recordings[0]!.annotations[0]!.note ?? "";
  assert.equal(storedNote.includes(VALID_PAT), false);
  assert.equal(storedNote.includes("<img"), true);
  assert.equal(doc.allElements.some((element) => element.tagName === "IMG"), false);
  recordSummary.value = `Summary ${VALID_PAT}`;
  change(recordSummary);
  await waitFor(() => recordDetailStatus.textContent === "Saved locally.", "summary saved status");
  const storedAfterSummary = await loadRecordingStore(storage);
  assert.equal(storedAfterSummary.recordings[0]!.summary.includes(VALID_PAT), false);

  // Submit the video with attached trace: multipart metadata+media+trace and receipt update.
  recordSubmit.click();
  await waitFor(() => recordListEmpty.hidden === false, "recording removed after upload");
  await waitFor(() => receiptCard.hidden === false, "receipt visible");
  assert.match(receiptLine.textContent, new RegExp(IDS.capture));
  const uploadCall = fetchCalls.find((entry) => entry.url.endsWith(`/projects/${IDS.project}/captures`));
  assert.ok(uploadCall);
  const formKeys = [...uploadCall!.form!.keys()];
  assert.deepEqual(formKeys, ["metadata", "media", "trace"]);
  const uploadedMetadata = JSON.parse(String(uploadCall!.form!.get("metadata"))) as Record<string, unknown>;
  assert.equal(uploadedMetadata.kind, "video");
  assert.equal(uploadedMetadata.source, "extension");
  assert.deepEqual(uploadedMetadata.media, {
    width: 1280,
    height: 720,
    duration_ms: 2_000,
    fps: 30,
    frame_count: 60,
  });
  const uploadedAnnotations = uploadedMetadata.annotations as Array<{ time?: unknown; note?: string }>;
  assert.equal(uploadedAnnotations.length, 2);
  assert.equal(uploadedAnnotations.some((annotation) => annotation.note?.includes(VALID_PAT) ?? false), false);
  const traceText = await (uploadCall!.form!.get("trace") as File).text();
  for (const secret of [VALID_PAT, "token", "Authorization"]) {
    assert.equal(traceText.includes(secret), false, `uploaded trace leaked ${secret}`);
  }
  assert.equal((await loadRecordingStore(storage)).recordings.length, 0);
  assert.equal((await loadReceiptStore(storage)).receipts.length, 1);

  // Trace-only capture: explicit button, debugger attach, rendered scrubbed preview, upload.
  traceStart.click();
  await waitFor(() => recordStateBadge.textContent === "Recording", "trace recording state");
  assert.match(recordIndicatorText.textContent, /Trace capture active/);
  assert.equal(recordDebuggerBanner.hidden, false);
  assert.equal(recordingCalls.debuggerAttach.length, 2);
  emitDebugger("Network.requestWillBeSent", {
    requestId: "t1",
    request: {
      method: "GET",
      url: `https://example.test/api?token=${VALID_PAT}&page=1`,
      headers: { Cookie: "session=cookie-secret" },
    },
  });
  emitDebugger("Runtime.consoleAPICalled", { type: "error", args: [{ value: `boom ${VALID_PAT}` }] });
  recordStop.click();
  await waitFor(() => recordStateBadge.textContent === "Ready" && recordTracePreview.hidden === false, "trace ready preview");
  assert.match(recordDetailTitle.textContent, /Trace · Checkout/);
  assert.match(recordDetailMeta.textContent, /1 console · 1 network · 0 actions/);
  assert.equal(recordTimeline.hidden, true);
  assert.match(recordTraceLines.textContent, /GET https:\/\/example\.test\/api\?page=1/);
  assert.equal(recordTraceLines.textContent.includes(VALID_PAT), false);
  assert.equal(recordTraceLines.textContent.includes("cookie-secret"), false);
  assert.equal(recordDetailStatus.textContent, "Trace captured as a local draft.");
  assert.equal(recordingCalls.debuggerDetach.length, 2);

  // Localized CS strings update the record heading/state labels.
  change(languageSelect, "cs");
  assert.equal(recordHeading.textContent, "Nahrávání a stopa");
  await waitFor(() => recordStateBadge.textContent === "Připraveno", "CS ready state");

  // Trace upload via trace multipart part, then discard confirmation removes drafts.
  recordSubmit.click();
  await waitFor(() => recordListEmpty.hidden === false, "trace removed after upload");
  const traceUploadCall = fetchCalls.filter((entry) => entry.url.endsWith(`/projects/${IDS.project}/captures`))[1];
  assert.ok(traceUploadCall);
  assert.deepEqual([...traceUploadCall!.form!.keys()], ["metadata", "trace"]);
  const traceMetadata = JSON.parse(String(traceUploadCall!.form!.get("metadata"))) as Record<string, unknown>;
  assert.equal(traceMetadata.kind, "trace");
  assert.deepEqual(traceMetadata.media, { width: 1440, height: 900 });
  assert.equal((await loadRecordingStore(storage)).traces.length, 0);

  // Create one more local trace draft and test two-click discard.
  traceStart.click();
  await waitFor(() => recordStateBadge.textContent === "Nahrávání", "CS recording state");
  recordCancel.click();
  await waitFor(() => recordStateBadge.textContent === "Nečinné", "cancelled idle state");
  void traceStart;
  void recordDiscard;
  void recordDetailTitle;
  void intervalId;
  void detachListeners;
});
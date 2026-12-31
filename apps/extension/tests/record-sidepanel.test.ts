/**
 * Component test for the P5-04 recording/trace side-panel flow against the minimal DOM shim,
 * mocked chrome APIs (permissions, tabs, storage events), real router + RecordingManager and
 * fake fetch. Asserts rendered state badges/indicator/timeline markers, persisted drafts and
 * multipart upload payloads.
 */
import test from "node:test";
import { resolveObjectURL } from "node:buffer";
import { createHash } from "node:crypto";
import { deflateSync, crc32 } from "node:zlib";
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
  IndexedDbRecordingMediaStore,
  persistRecordingStore,
} from "../src/lib/recording-drafts.ts";
import { loadReceiptStore, RECEIPTS_STORAGE_KEY } from "../src/lib/offline.ts";
import { RecordingManager } from "../src/background/recording.ts";
import { createMemoryStorage, type StorageAreaLike } from "../src/lib/storage.ts";
import { FakeCanvas, FakeDocument, FakeElement, FakeEvent, FakeVideo, parseHtmlIntoDocument } from "./fake-dom.ts";
import {
  BASE_DATE,
  BASE_TIME,
  IDS,
  OTHER_PAT,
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

test("side panel recording/trace flow: explicit consent, consent gating, timeline annotations, upload and CS strings", async (ctx) => {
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

  const original = await saveConfig(
    {
      server_url: "https://atrium.test",
      token: VALID_PAT,
      connected: true,
      connected_at: BASE_TIME,
      project_id: IDS.project,
      profile: { account_id: IDS.user, display_name: "Operator", email: null, scopes: ["capture:write", "task:read", "artifact:read"], read_only: false },
      projects: [{ id: IDS.project, name: "Atrium", role: "member" }],
    },
    storage,
  );

  const fetchCalls: Array<{ url: string; init: RequestInit; form?: FormData }> = [];
  const hash = (bytes: Uint8Array | string) => `sha256:${createHash("sha256").update(bytes).digest("hex")}`;
  const source = { artifact_id: newUuidV7(), mime: "video/webm", size_bytes: 10, sha256: hash("0123456789"),
    width: 1280, height: 720, duration_ms: 2000 };
  const number = (n: number) => { const b = Buffer.alloc(4); b.writeUInt32BE(n); return b; };
  const chunk = (name: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(name), data]);
    return Buffer.concat([number(data.length), body, number(crc32(body))]);
  };
  const png = Buffer.concat([Buffer.from("89504e470d0a1a0a", "hex"),
    chunk("IHDR", Buffer.concat([number(320), number(180), Buffer.from([8, 2, 0, 0, 0])])),
    chunk("IDAT", deflateSync(Buffer.alloc(961 * 180))), chunk("IEND", Buffer.alloc(0))]);
  const sheet = { artifact_id: newUuidV7(), kind: "contact_sheet", status: "ready", source_artifact_id: source.artifact_id,
    mime: "image/png", sha256: hash(png), size_bytes: png.length, width: 320, height: 180, timestamps_ms: [0, 333, 888, 2000] };
  const capture = { id: IDS.capture, schema_version: 1, project_id: IDS.project, round_id: IDS.round, kind: "video",
    source: "extension", status: "submitted", created_by: { kind: "user", id: IDS.user }, media: source,
    derivation: { status: "ready", artifacts: [sheet] } };
  let hostAllowed = true;
  const previewPath = `/api/v1/artifacts/${sheet.artifact_id}/preview`;
  const capturePath = `/api/v1/captures/${IDS.capture}`;
  const previewCalls = () => fetchCalls.filter(c => c.url.endsWith(capturePath) || c.url.includes(previewPath));
  let stallUpload = true;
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
      return jsonResponse({ items: [{ id: IDS.task, project_id: IDS.project, title: "Fix overlap", kind: "visual_task", status: "backlog" }] });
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
      if (stallUpload) return new Promise<Response>(() => {});
      const metadata = JSON.parse(String(form?.get("metadata") ?? "{}")) as { kind?: string };
      assert.equal(metadata.kind === "video" || metadata.kind === "trace", true);
      return jsonResponse(
        {
          capture: metadata.kind === "video" ? capture : { id: IDS.capture, kind: metadata.kind },
          round: { id: IDS.round, round_number: 1 },
          uploaded_parts: [],
        },
        201,
      );
    }
    if (url.endsWith(capturePath)) return jsonResponse(capture);
    if (url.endsWith(`${previewPath}/descriptor`)) return Response.json({
      artifact_id: sheet.artifact_id, state: "available", project_id: IDS.project, size_bytes: png.length,
      sha256: sheet.sha256, mime: sheet.mime,
    }, { headers: { "cache-control": "no-store" } });
    if (url.endsWith(previewPath)) return new Response(png, { headers: {
      "cache-control": "no-store", "x-atrium-preview-state": "available", "content-type": "image/png",
    } });
    return jsonResponse({ error: { code: "not_found", message: "no route" } }, 404);
  }) as typeof fetch;

  const mediaStore = new MemoryRecordingMediaStore();
  const reads = ctx.mock.method(IndexedDbRecordingMediaStore.prototype, "get", mediaStore.get.bind(mediaStore));
  ctx.mock.method(IndexedDbRecordingMediaStore.prototype, "revision", mediaStore.revision.bind(mediaStore));
  let nowMs = BASE_DATE.getTime();
  let idCounter = 0;
  const recordingCalls = {
    permissionRequests: [] as Array<{ permissions?: string[] }>,
    permissionRemovals: [] as Array<{ permissions?: string[] }>,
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
      remove: async query => {
        recordingCalls.permissionRemovals.push(query);
        return true;
      },
    },
    offscreen: {
      ensureDocument: async () => {},
      closeDocument: async () => {},
      hasDocument: async () => true,
      send: async (message) => {
        recordingCalls.offscreenSends.push(message);
        return { ok: true, captureStopped: (message as { type: string }).type === MSG.offscreenRecordingStop };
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
  let notify = (_message: unknown) => {};
  const router = createRouter({
    uploadsChanged: () => notify({ type: "atrium.uploads.changed" }),
    storage,
    sessionStorage: createMemoryStorage(),
    now: () => new Date(nowMs),
    newId: () => newUuidV7(1_700_100_000_000 + fetchCalls.length),
    fetchImpl,
    hasOriginPermission: async () => hostAllowed,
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
  const events = new FakeDocument();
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
    addEventListener: events.addEventListener.bind(events),
  };
  globalObject.getComputedStyle = () => ({
    getPropertyValue: (name: string) => (name === "--atrium-annotation-red" ? "#f43f5e" : ""),
  });
  globalObject.CustomEvent = FakeEvent;
  let blockSummary = false;
  let delayedSummary: Promise<unknown> | undefined;
  let pendingGrant: Promise<boolean> | undefined;
  let delayStop: Promise<void> | undefined;
  let navigated: (tab: number, change: { status?: string; url?: string }) => void = () => {};
  globalObject.chrome = {
    runtime: {
      getManifest: () => ({ version: "0.1.0" }),
      sendMessage: (message: { type: string }) => {
        if (message.type === MSG.recordingStop && delayStop) {
          const stopped = router.handleMessage(message);
          return delayStop.then(() => stopped);
        }
        if (message.type === MSG.recordingSetSummary) {
          if (delayedSummary) return delayedSummary;
          if (blockSummary) return Promise.resolve({ ok: false, error: { code: "extension_error", message: "Save failed" } });
        }
        return router.handleMessage(message);
      },
      connect: () => ({ name: "atrium-sidepanel", onDisconnect: { addListener: () => {} },
        onMessage: { addListener: (listener: typeof notify) => { notify = listener; } } }),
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
        return pendingGrant ?? permissionGranted;
      },
      remove: async () => true,
    },
    tabs: {
      query: async () => [{ id: 7, windowId: 3, url: "https://example.test/checkout", title: "Checkout" }],
      onActivated: { addListener: () => {} },
      onUpdated: { addListener: (listener: typeof navigated) => { navigated = listener; } },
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

  recordStart.click();
  const confirmation = byId("record-confirmation");
  const confirm = byId("record-confirm");
  await waitFor(() => !confirmation.hidden, "confirm before recording");
  assert.match(byId("record-target").textContent, /https:\/\/example\.test/);
  assert.match(byId("record-target").textContent, /without audio/);
  assert.equal(recordingCalls.permissionRequests.length, 0);
  assert.equal((await loadRecordingStatus(storage)).state, "idle");
  change(languageSelect, "cs");
  assert.match(byId("record-target").textContent, /Nahrát https:\/\/example\.test bez zvuku/);
  assert.equal(confirm.textContent, "Spustit nahrávání");
  change(languageSelect, "en");
  assert.equal(confirm.textContent, "Start recording");
  byId("record-back").click();
  assert.equal(confirmation.hidden, true);
  assert.equal(doc.activeElement, recordStart);
  assert.equal(recordingCalls.permissionRequests.length, 0);

  // Permission denial surfaces localized error and does not start a recording.
  permissionGranted = false;
  recordStart.click();
  await waitFor(() => !confirmation.hidden, "confirm recording permissions");
  confirm.click();
  await waitFor(() => recordStatus.textContent.includes("permission was not granted"), "permission denied message");
  assert.equal(recordingCalls.permissionRequests.length, 1);
  assert.equal((await loadRecordingStatus(storage)).state, "idle");

  // The native permission result can arrive after this tab has navigated.
  permissionGranted = true;
  let grant!: (value: boolean) => void;
  pendingGrant = new Promise<boolean>(resolve => { grant = resolve; });
  recordTraceConsent.checked = true;
  recordStart.click();
  await waitFor(() => !confirmation.hidden, "review video with debugger");
  assert.equal(recordTraceConsent.checked, false);
  confirm.click();
  await waitFor(() => recordingCalls.permissionRequests.length === 2, "permission pending");
  navigated(7, { status: "loading" });
  assert.equal(confirmation.hidden, true);
  grant(true);
  pendingGrant = undefined;
  await waitFor(() => !recordStart.disabled, "navigation cancelled recording start");
  assert.deepEqual(recordingCalls.permissionRemovals, [{ permissions: ["offscreen"] }]);
  assert.equal(recordingCalls.debuggerAttach.length, 0);
  assert.equal(recordingCalls.offscreenSends.length, 0);
  assert.equal((await loadRecordingStatus(storage)).state, "idle");

  // Explicit click with consent checkbox and permission grant starts recording.
  permissionGranted = true;
  recordTraceConsent.checked = true;
  recordStart.click();
  await waitFor(() => !confirmation.hidden, "confirm video with trace");
  assert.match(byId("record-target").textContent, /debugger/);
  assert.match(byId("record-target").textContent, /sensitive data/);
  confirm.click();
  await waitFor(() => recordStateBadge.textContent === "Recording", "recording state badge");
  assert.equal(confirmation.hidden, true);
  assert.equal(recordTraceConsent.checked, false);
  assert.equal(recordIndicator.hidden, false);
  assert.match(recordIndicatorText.textContent, /Recording tab/);
  assert.equal(recordDebuggerBanner.hidden, false);
  assert.deepEqual(recordingCalls.permissionRequests[2], { permissions: ["offscreen"] });
  assert.equal(recordingCalls.debuggerAttach.length, 1);
  assert.equal(recordStart.disabled, true);
  assert.equal(recordStart.hidden, true);
  assert.equal(recordStop.hidden, false);
  assert.equal(recordCancel.hidden, false);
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
  for (let i = 1; i < 9; i++) {
    emitDebugger("Runtime.consoleAPICalled", { type: "log", args: [{ value: `line-${i} <b>text</b>` }] });
  }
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
    duration_ms: 3_545,
    playback_ms: 2_000,
    frame_gap: { start_ms: 325, end_ms: 1_755 },
    media_revision: await manager.mediaStore.revision(liveRecordingId),
    size_bytes: 10,
    chunks: 1,
    stop_reason: "user",
    truncated: false,
    warnings: [{ code: "duration_warning", detail: "near cap" }],
  });
  await waitFor(() => recordStateBadge.textContent === "Ready", "ready state");
  assert.equal(recordDetail.hidden, false);
  assert.equal(recordListEmpty.hidden, true);
  assert.match(recordDetailTitle.textContent, /Video · Checkout/);
  assert.equal(recordDetailMeta.textContent, "1280×720 px · 00:02.000 · 0 annotation(s)");
  assert.match(recordStatus.textContent, /00:03\.545.*00:02\.000/);
  assert.equal(recordStatus.dataset.tone, "warn");
  assert.doesNotMatch(recordStatus.textContent, /duration_warning|near cap/);
  assert.equal(byId("record-frame-gap").hidden, false);
  assert.match(byId("record-frame-interval").textContent, /00:00\.325.*00:01\.755/);
  assert.equal(byId("record-review-gap").disabled, true);
  assert.equal(recordDraftList.children.length, 1);
  assert.match(recordDraftList.children[0]!.textContent, /Video · Checkout · Local/);
  assert.equal(recordTimeline.hidden, false);
  assert.equal(timelineTimecode.textContent, "00:00.000");
  assert.equal(recordDebuggerBanner.hidden, true);
  assert.equal(recordingCalls.debuggerDetach.length, 1);
  assert.equal(recordTracePreview.hidden, false);
  assert.match(byId("record-trace-note").textContent, /Review.*sensitive data/);
  assert.match(recordTraceLines.textContent, /live /);
  assert.doesNotMatch(recordTraceLines.textContent, /line-8/);
  assert.ok(!recordTraceLines.textContent.includes(VALID_PAT));
  assert.equal(byId("record-trace-page").textContent, "Entries 1–8 of 10");
  assert.equal(byId("record-trace-prev").disabled, true);
  byId("record-trace-next").click();
  assert.equal(byId("record-trace-page").textContent, "Entries 9–10 of 10");
  assert.match(recordTraceLines.textContent, /line-8 <b>text<\/b>/);
  assert.match(recordTraceLines.textContent, /click button#pay/);
  assert.equal(recordTraceLines.querySelector("b"), null);
  assert.equal(byId("record-trace-next").disabled, true);
  byId("record-trace-prev").click();
  assert.equal(byId("record-trace-page").textContent, "Entries 1–8 of 10");
  byId("record-trace-next").click();

  // Timeline keyboard/step/scrub/zoom/play controls update rendered timecode.
  const video = byId<FakeVideo>("record-video");
  await flush();
  assert.match(video.src, /^blob:/);
  const initialUrl = video.src;
  assert.equal(await resolveObjectURL(initialUrl)?.text(), "0123456789");
  assert.equal(timelinePlay.disabled, true);
  video.readyState = 1;
  video.dispatchEvent(new FakeEvent("loadedmetadata"));
  assert.equal(video.hidden, true);
  assert.equal(recordSubmit.disabled, true);
  video.readyState = 2;
  video.dispatchEvent(new FakeEvent("loadeddata"));
  assert.equal(video.hidden, false);
  assert.equal(timelinePlay.disabled, false);
  assert.equal(byId("record-review-gap").disabled, false);
  assert.equal(byId("record-review-gap").getAttribute("aria-describedby"), "record-frame-interval");
  byId("record-review-gap").click();
  assert.equal(video.paused, true);
  assert.equal(video.currentTime, 0.325);
  assert.equal(timelineTimecode.textContent, "00:00.325");
  assert.equal(timelineNextFrame.getAttribute("aria-label"), "Step forward (33 ms)");
  const strip = byId("record-contact-sheet");
  const frames = byId("record-frames");
  const toggleFrames = byId("record-frames-toggle");
  const frameStatus = byId("record-contact-sheet-text");
  const decoders = () => doc.allElements.filter((el): el is FakeVideo => el instanceof FakeVideo && el !== video);
  assert.equal(strip.hidden, false);
  assert.equal(decoders().length, 0);
  assert.equal(frames.children.length, 0);
  await video.play();
  video.currentTime = 0.8;
  toggleFrames.click();
  const decoder = decoders()[0]!;
  assert.equal(decoder.src, initialUrl);
  assert.equal(decoder.muted, true);
  assert.equal(toggleFrames.textContent, "Cancel");
  decoder.dispatchEvent(new FakeEvent("loadeddata"));
  for (let index = 0; index < 5; index++) {
    assert.equal(decoder.currentTime, (index * 400 + 200) / 1000);
    decoder.dispatchEvent(new FakeEvent("seeked"));
  }
  assert.equal(decoder.src, "");
  assert.equal(video.currentTime, 0.8);
  assert.equal(video.paused, false);
  assert.equal(frames.children.length, 5);
  assert.equal(toggleFrames.getAttribute("aria-expanded"), "true");
  const buttons = frames.querySelectorAll("button");
  assert.equal(buttons.length, 5);
  buttons.forEach((button, index) => {
    const canvas = button.querySelector("canvas") as FakeCanvas;
    assert.equal(canvas.draws.length, 1);
    assert.equal(canvas.draws[0]!.source, decoder);
    assert.equal(canvas.draws[0]!.seconds, (index * 400 + 200) / 1000);
    assert.ok(canvas.width > 0 && canvas.width <= 160 && canvas.height > 0 && canvas.height <= 90);
    assert.equal(button.type, "button");
    assert.ok(button.getAttribute("aria-label")?.includes(button.textContent));
  });
  buttons[0]!.focus();
  buttons[0]!.dispatchEvent(new FakeEvent("keydown", { key: "ArrowRight" }));
  assert.equal(doc.activeElement, buttons[1]);
  buttons[1]!.dispatchEvent(new FakeEvent("keydown", { key: "End" }));
  assert.equal(doc.activeElement, buttons[4]);
  buttons[4]!.dispatchEvent(new FakeEvent("keydown", { key: "Home" }));
  assert.equal(doc.activeElement, buttons[0]);
  buttons[1]!.click();
  assert.equal(video.paused, true);
  assert.equal(video.currentTime, 0.6);
  assert.equal(timelineTimecode.textContent, "00:00.600");
  toggleFrames.click();
  assert.equal(frames.children.length, 0);
  toggleFrames.click();
  const unavailable = decoders().at(-1)!;
  unavailable.seekable.length = 0;
  unavailable.dispatchEvent(new FakeEvent("loadeddata"));
  assert.equal(unavailable.src, "");
  assert.match(frameStatus.textContent, /seek/i);
  assert.equal(frames.children.length, 0);
  // MediaRecorder WebM starts at Infinity in Chromium. A seek can reveal
  // a shorter duration after one or more thumbnails have been decoded.
  toggleFrames.click();
  const shortened = decoders().at(-1)!;
  shortened.dispatchEvent(new FakeEvent("loadeddata"));
  shortened.dispatchEvent(new FakeEvent("seeked"));
  assert.equal(shortened.currentTime, 0.6);
  shortened.duration = 1.4;
  shortened.dispatchEvent(new FakeEvent("seeked"));
  for (const ms of [140, 420, 700, 980, 1260]) {
    assert.equal(shortened.currentTime, ms / 1000);
    shortened.dispatchEvent(new FakeEvent("seeked"));
  }
  assert.deepEqual(frames.querySelectorAll("button").map(button => button.textContent),
    ["00:00.140", "00:00.420", "00:00.700", "00:00.980", "00:01.260"]);
  frames.querySelectorAll("button")[2]!.click();
  assert.equal(video.currentTime, 0.7);
  assert.equal(shortened.src, "");
  toggleFrames.click();
  toggleFrames.click();
  const cancelled = decoders().at(-1)!;
  cancelled.dispatchEvent(new FakeEvent("loadeddata"));
  toggleFrames.click();
  assert.equal(cancelled.src, "");
  cancelled.dispatchEvent(new FakeEvent("seeked"));
  assert.equal(frames.children.length, 0);
  toggleFrames.click();
  const errored = decoders().at(-1)!;
  errored.dispatchEvent(new FakeEvent("loadeddata"));
  errored.dispatchEvent(new FakeEvent("seeked"));
  errored.dispatchEvent(new FakeEvent("error"));
  assert.equal(errored.src, "");
  assert.equal(frames.children.length, 0);
  assert.match(frameStatus.textContent, /Could not read/);
  assert.equal(toggleFrames.getAttribute("aria-expanded"), "false");
  assert.equal(timelinePlay.disabled, false);
  assert.equal(video.currentTime, 0.7);
  assert.equal(video.src, initialUrl);
  let expire: (() => void) | undefined;
  const timer = ctx.mock.method(window, "setTimeout", (fn: () => void, delay: number) => {
    assert.ok(delay > 0 && delay <= 15_000);
    expire = fn;
    return 0;
  });
  toggleFrames.click();
  timer.mock.restore();
  const timedOut = decoders().at(-1)!;
  assert.ok(expire);
  expire();
  assert.equal(timedOut.src, "");
  timedOut.dispatchEvent(new FakeEvent("loadeddata"));
  assert.equal(frames.children.length, 0);
  assert.equal(frameStatus.dataset.tone, "warn");
  assert.equal(video.src, initialUrl);
  input(timelineScrub, "0");
  timelineNextFrame.click();
  assert.equal(video.currentTime, 0.033);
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
  assert.equal(video.paused, false);
  assert.equal(intervalId, 0);
  video.currentTime = 1.7776;
  video.dispatchEvent(new FakeEvent("timeupdate"));
  assert.equal(timelineTimecode.textContent, "00:01.778");
  assert.equal(timelineScrub.value, "1778");
  assert.equal(video.currentTime, 1.7776);
  timelinePlay.click();
  assert.equal(video.paused, true);
  assert.equal(timelinePlay.textContent, "Play");
  await video.play();
  assert.equal(timelinePlay.textContent, "Pause");
  video.currentTime = 2;
  video.ended = true;
  video.paused = true;
  video.dispatchEvent(new FakeEvent("ended"));
  assert.equal(timelineTimecode.textContent, "00:02.000");
  assert.equal(timelinePlay.textContent, "Play");
  timelinePlay.click();
  assert.equal(video.currentTime, 0);
  video.ended = false;
  video.currentTime = 0.5;
  timelineNextFrame.click();
  assert.equal(video.paused, true);
  assert.equal(video.currentTime, 0.533);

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
  rangeButton.click();
  assert.equal(video.currentTime, 0.1);
  assert.equal(timelineScrub.value, "100");
  (timelineTrack.children[0] as FakeElement).click();
  assert.equal(video.currentTime, 1.5);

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
  timelineUndo.click();
  await waitFor(() => recordAnnotationList.children.length === 1, "undo keeps the edited marker");
  assert.equal((await loadRecordingStore(storage)).recordings[0]!.annotations[0]!.note, storedNote);
  timelineRedo.click();
  await waitFor(() => recordAnnotationList.children.length === 2, "redo keeps the edited marker");
  assert.equal((recordAnnotationList.children[0] as FakeElement).querySelector("textarea")!.value, storedNote);
  blockSummary = true;
  recordSummary.value = "Unsaved recording";
  change(recordSummary);
  byId("export-bundle").click();
  await waitFor(() => !byId("export-bundle").disabled, "failed save stops export");
  assert.equal(doc.allElements.some(el => el.download?.endsWith(".json")), false);
  assert.equal(recordSummary.value, "Unsaved recording");
  blockSummary = false;
  let release!: () => void;
  delayedSummary = new Promise(resolve => {
    release = () => resolve({ ok: false, error: { code: "extension_error", message: "Old account" } });
  });
  recordSummary.value = "Old account";
  change(recordSummary);
  await new Promise(resolve => setImmediate(resolve));
  const beforeSwitch = (await loadRecordingStore(storage)).recordings[0]!;
  const queuedNote = recordAnnotationList.querySelector("textarea")!;
  queuedNote.value = "Do not replay";
  change(queuedNote);
  byId("export-bundle").click();
  await saveConfig({ ...original, token: OTHER_PAT, profile: { ...original.profile!, account_id: IDS.draft2 } }, storage);
  await waitFor(() => recordSummary.value === beforeSwitch.summary, "replacement account clears local edits");
  assert.equal(byId("record-trace-page").textContent, "Entries 1–8 of 10");
  release();
  await waitFor(() => !byId("export-bundle").disabled, "old recording export cancelled");
  assert.equal(recordDetailStatus.textContent, "");
  assert.equal(doc.allElements.some(el => el.download?.endsWith(".json")), false);
  assert.deepEqual((await loadRecordingStore(storage)).recordings[0], beforeSwitch);
  delayedSummary = undefined;
  await saveConfig(original, storage);
  await new Promise(resolve => setImmediate(resolve));
  recordSummary.value = `Summary ${VALID_PAT}`;
  change(recordSummary);
  byId("export-bundle").click();
  await waitFor(() => !byId("export-bundle").disabled, "export after retry");
  const json = doc.allElements.find(el => el.download?.endsWith(".json"))!;
  const contents = await resolveObjectURL(json.href)!.text();
  assert.ok(contents.includes("Summary") && !contents.includes(VALID_PAT));
  URL.revokeObjectURL(json.href);
  await waitFor(() => recordDetailStatus.textContent === "Saved locally.", "summary saved status");
  const storedAfterSummary = await loadRecordingStore(storage);
  assert.equal(storedAfterSummary.recordings[0]!.summary.includes(VALID_PAT), false);
  assert.equal(video.src, initialUrl);
  assert.equal(reads.mock.callCount(), 1);
  const saved = storedAfterSummary.recordings[0]!;
  assert.equal(saved.media_revision, await mediaStore.revision(saved.draft_id));
  assert.doesNotMatch(contents, /media_revision/);
  const { media_revision: _local, ...portable } = saved;
  const missing = { ...portable, draft_id: newUuidV7(), media_omitted: true, trace: undefined };
  toggleFrames.click();
  const interrupted = decoders().at(-1)!;
  interrupted.dispatchEvent(new FakeEvent("loadeddata"));
  interrupted.dispatchEvent(new FakeEvent("seeked"));
  await video.play();
  await persistRecordingStore({ ...storedAfterSummary, active_id: missing.draft_id, recordings: [saved, missing] }, storage);
  await waitFor(() => video.hidden, "detached video");
  assert.equal(recordTracePreview.hidden, true);
  assert.equal(recordTraceLines.textContent, "");
  assert.equal(byId("record-trace-page").textContent, "");
  assert.equal(video.paused, true);
  assert.equal(video.src, "");
  assert.equal(resolveObjectURL(initialUrl), undefined);
  assert.equal(interrupted.src, "");
  interrupted.dispatchEvent(new FakeEvent("seeked"));
  buttons[0]!.click();
  assert.equal(timelineTimecode.textContent, "00:00.000");
  assert.equal(strip.hidden, true);
  assert.equal(frames.children.length, 0);
  assert.equal(timelinePlay.disabled, true);
  assert.match(byId("record-media-status").textContent, /omitted/i);
  assert.equal(recordSubmit.disabled, true);
  assert.equal(recordAnnotationList.children.length, 2);
  await persistRecordingStore(storedAfterSummary, storage);
  await waitFor(() => video.src.startsWith("blob:"), "restored video");
  video.dispatchEvent(new FakeEvent("loadeddata"));
  const restoredUrl = video.src;

  // Submit the video with attached trace: multipart metadata+media+trace and receipt update.
  nowMs = Date.now() - 10;
  recordSubmit.click();
  const progress = byId("record-upload-status");
  await waitFor(() => progress.textContent.includes("Sending"), "multipart transfer");
  assert.equal(progress.getAttribute("role"), "status");
  assert.doesNotMatch(progress.textContent, /%/);
  // Another panel can begin capture while this panel is waiting for upload.
  // It must still be possible to stop or cancel that exact recording here.
  const startElsewhere = () => manager.startRecording({
    userInitiated: true, tab: { id: 7, windowId: 3, url: "https://example.test/checkout" },
  });
  const live = await startElsewhere();
  await waitFor(() => recordStateBadge.textContent === "Recording", "concurrent recording");
  assert.equal(recordStop.disabled, false);
  assert.equal(recordCancel.disabled, false);
  assert.equal(byId("clear-drafts").disabled, true);
  let releaseStop!: () => void;
  delayStop = new Promise(resolve => { releaseStop = resolve; });
  recordStop.click();
  await waitFor(() => recordStateBadge.textContent === "Processing", "stopping while sending");
  assert.deepEqual(recordingCalls.offscreenSends.at(-1), {
    type: MSG.offscreenRecordingStop, recordingId: live.recording_id,
  });
  assert.equal(recordCancel.disabled, false);
  recordCancel.click();
  await waitFor(() => recordStateBadge.textContent === "Idle", "cancel during delayed Stop reply");
  assert.equal(await manager.activeSession(), null);
  assert.equal(byId("export-bundle").disabled, true, "the previous upload still owns the busy state");
  const replacement = await startElsewhere();
  await waitFor(() => recordStateBadge.textContent === "Recording", "new recording");
  releaseStop();
  delayStop = undefined;
  await new Promise(resolve => setImmediate(resolve));
  assert.equal((await manager.activeSession())?.recording_id, replacement.recording_id);
  assert.match(recordStatus.textContent, /Recording started/);
  assert.equal(recordDetailStatus.textContent.includes("Processing"), false);
  recordCancel.click();
  await waitFor(() => recordStateBadge.textContent === "Idle", "cancel replacement");
  assert.equal(progress.dataset.phase, "sending");
  const cancel = byId("record-upload-cancel");
  assert.equal(cancel.hidden || cancel.disabled, false);
  cancel.click();
  const retry = byId("record-upload-retry");
  await waitFor(() => !retry.hidden && !retry.disabled, "manual retry after cancellation");
  assert.match(progress.textContent, /cancelled/i);
  assert.equal(video.src, restoredUrl);
  assert.equal(fetchCalls.at(-1)?.init.signal?.aborted, true);
  stallUpload = false;
  retry.click();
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
  });
  const uploadedAnnotations = uploadedMetadata.annotations as Array<{ time?: unknown; note?: string }>;
  assert.equal(uploadedAnnotations.length, 2);
  assert.equal(uploadedAnnotations.some((annotation) => annotation.note?.includes(VALID_PAT) ?? false), false);
  const traceText = await (uploadCall!.form!.get("trace") as File).text();
  for (const secret of [VALID_PAT, "token", "Authorization"]) {
    assert.equal(traceText.includes(secret), false, `uploaded trace leaked ${secret}`);
  }
  assert.equal((await loadRecordingStore(storage)).recordings.length, 0);
  assert.equal(recordTracePreview.hidden, true);
  assert.equal(recordTraceLines.textContent, "");
  assert.equal(resolveObjectURL(restoredUrl), undefined);
  assert.equal(video.src, "");
  assert.equal((await loadReceiptStore(storage)).receipts.length, 1);
  const stored = (await storage.get(RECEIPTS_STORAGE_KEY))[RECEIPTS_STORAGE_KEY] as { receipts: Record<string, unknown>[] };
  const uploaded = stored.receipts[0]!;
  assert.equal(uploaded.kind, "video");
  assert.deepEqual(uploaded.media, source);
  const container = byId("receipt-contact-sheet");
  const toggleSheet = () => container.children[0] as FakeElement;
  await waitFor(() => !container.hidden && !!toggleSheet(), "server preview available on demand");
  assert.equal(previewCalls().length, 0);
  hostAllowed = false;
  toggleSheet().click();
  await waitFor(() => container.textContent.includes("unavailable"), "no host permission");
  assert.equal(previewCalls().length, 0);
  hostAllowed = true;
  toggleSheet().click();
  await waitFor(() => container.textContent.includes("00:02.000"), "verified server preview");
  assert.equal(previewCalls().length, 3);
  assert.ok(doc.allElements.some(el => el.tagName === "IMG" &&
    el.getAttribute("src") === `data:image/png;base64,${png.toString("base64")}`));
  await saveConfig({ ...original, profile: { ...original.profile!, scopes: ["capture:write"] } }, storage);
  await waitFor(() => container.hidden && !container.children.length, "read scopes removed");
  await saveConfig(original, storage);
  await waitFor(() => !container.hidden, "preview control restored");
  const legacy = await loadReceiptStore(storage);
  delete legacy.receipts[0]!.kind;
  delete legacy.receipts[0]!.media;
  await storage.set({ [RECEIPTS_STORAGE_KEY]: legacy });
  await waitFor(() => container.hidden && !container.children.length, "old receipt cannot request a preview");
  assert.equal(previewCalls().length, 3);

  // Trace-only capture: explicit button, debugger attach, rendered scrubbed preview, upload.
  traceStart.click();
  await waitFor(() => !confirmation.hidden, "confirm standalone trace");
  assert.equal(recordingCalls.debuggerAttach.length, 1);
  assert.match(byId("record-target").textContent, /debugger/);
  assert.doesNotMatch(byId("record-target").textContent, /without audio/);
  confirm.click();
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
  assert.equal(byId("record-frame-gap").hidden, true);
  assert.equal(byId("record-frame-interval").textContent, "");
  assert.match(recordDetailTitle.textContent, /Trace · Checkout/);
  assert.match(recordDetailMeta.textContent, /1 console · 1 network · 0 actions/);
  assert.equal(recordTimeline.hidden, true);
  assert.match(recordTraceLines.textContent, /GET https:\/\/example\.test\/api\?page=1/);
  assert.equal(recordTraceLines.textContent.includes(VALID_PAT), false);
  assert.equal(recordTraceLines.textContent.includes("cookie-secret"), false);
  assert.equal(byId("record-trace-paging").hidden, true);
  assert.equal(recordDetailStatus.textContent, "Trace captured as a local draft.");
  assert.equal(recordingCalls.debuggerDetach.length, 2);

  // Localized CS strings update the record heading/state labels.
  change(languageSelect, "cs");
  assert.equal(recordHeading.textContent, "Nahrávání a stopa");
  await waitFor(() => recordStateBadge.textContent === "Připraveno", "CS ready state");
  assert.match(byId("record-trace-note").textContent, /citlivé údaje/);

  // Trace upload via trace multipart part, then discard confirmation removes drafts.
  stallUpload = true;
  recordSubmit.click();
  await waitFor(() => progress.dataset.phase === "sending", "CS trace transfer");
  assert.match(progress.textContent, /Odesílám do Atria/);
  assert.equal(cancel.textContent, "Zrušit odesílání");
  cancel.click();
  await waitFor(() => !retry.hidden && !retry.disabled && progress.textContent.includes("zrušeno"), "CS trace stopped");
  assert.equal(retry.textContent, "Opakovat odeslání");
  assert.equal((await loadRecordingStore(storage)).traces.length, 1);
  stallUpload = false;
  retry.click();
  await waitFor(() => recordListEmpty.hidden === false, "trace removed after upload");
  const uploads = fetchCalls.filter((entry) => entry.url.endsWith(`/projects/${IDS.project}/captures`));
  assert.equal(uploads.length, 4);
  const keys = uploads.map(call => new Headers(call.init.headers).get("Idempotency-Key"));
  assert.equal(keys[0], keys[1]);
  assert.equal(keys[2], keys[3]);
  assert.notEqual(keys[0], keys[2]);
  const traceUploadCall = uploads[3];
  assert.ok(traceUploadCall);
  assert.deepEqual([...traceUploadCall!.form!.keys()], ["metadata", "trace"]);
  const traceMetadata = JSON.parse(String(traceUploadCall!.form!.get("metadata"))) as Record<string, unknown>;
  assert.equal(traceMetadata.kind, "trace");
  assert.deepEqual(traceMetadata.media, { width: 1440, height: 900 });
  assert.equal((await loadRecordingStore(storage)).traces.length, 0);

  // Create one more local trace draft and test two-click discard.
  traceStart.click();
  await waitFor(() => !confirmation.hidden, "CS confirm standalone trace");
  assert.match(byId("record-target").textContent, /Ladicí nástroj/);
  assert.match(byId("record-target").textContent, /citlivé údaje/);
  confirm.click();
  await waitFor(() => recordStateBadge.textContent === "Nahrávání", "CS recording state");
  recordCancel.click();
  await waitFor(() => recordStateBadge.textContent === "Nečinné", "cancelled idle state");
  void traceStart;
  void recordDiscard;
  void recordDetailTitle;
  // A legacy draft with no revision can still reopen restored media.
  const legacyRecordings = { ...storedAfterSummary, recordings: [portable] };
  await persistRecordingStore(legacyRecordings, storage);
  await waitFor(() => byId("record-media-status").textContent.includes("chybí"), "missing video in Czech");
  assert.equal(timelinePlay.disabled, true);
  const inline = { ...portable, media_data_url: "data:video/webm;base64,MDEyMzQ1Njc4OQ==" };
  const large = { ...inline, media: { ...inline.media, width: 3840, height: 2160 } };
  await persistRecordingStore({ ...storedAfterSummary, recordings: [large] }, storage);
  await waitFor(() => video.src.startsWith("blob:"), "large local preview");
  const largeUrl = video.src;
  video.videoWidth = 3840;
  video.videoHeight = 2160;
  video.dispatchEvent(new FakeEvent("loadeddata"));
  const decoderCount = decoders().length;
  toggleFrames.click();
  assert.equal(decoders().length, decoderCount);
  assert.match(frameStatus.textContent, /rozlišení/i);
  assert.equal(recordSubmit.disabled, false);
  await persistRecordingStore({ ...storedAfterSummary, recordings: [inline] }, storage);
  await waitFor(() => video.src.startsWith("blob:") && video.src !== largeUrl, "inline preview");
  assert.equal(resolveObjectURL(largeUrl), undefined);
  video.videoWidth = 1280;
  video.videoHeight = 719;
  video.dispatchEvent(new FakeEvent("loadeddata"));
  assert.equal(video.hidden, true);
  assert.equal(recordSubmit.disabled, true);
  assert.match(byId("record-media-status").textContent, /rozměry/i);
  video.videoHeight = 720;
  recordDraftList.querySelector("button")!.click();
  await waitFor(() => video.src.startsWith("blob:"), "retry inline preview");
  const inlineUrl = video.src;
  video.dispatchEvent(new FakeEvent("loadeddata"));
  assert.match(toggleFrames.textContent, /snímky/i);
  toggleFrames.click();
  const failed = decoders().at(-1)!;
  assert.equal(failed.src, inlineUrl);
  video.dispatchEvent(new FakeEvent("error"));
  assert.equal(failed.src, "");
  assert.equal(strip.hidden, true);
  assert.equal(resolveObjectURL(inlineUrl), undefined);
  assert.equal(timelinePlay.disabled, true);
  assert.equal(byId("record-media-status").dataset.tone, "error");
  assert.equal(recordSubmit.disabled, false, "local decode errors do not prevent upload of existing bytes");
  await mediaStore.put(saved.draft_id, new Blob(["0123456789"], { type: "video/webm" }));
  await persistRecordingStore(storedAfterSummary, storage);
  await waitFor(() => byId("record-media-status").dataset.state === "mismatch", "replaced video blocked");
  assert.match(byId("record-media-status").textContent, /délka/);
  assert.equal(recordSubmit.disabled, true);
  assert.equal(video.src, "");
  await persistRecordingStore(legacyRecordings, storage);
  await waitFor(() => video.src.startsWith("blob:"), "reopened video");
  const lastUrl = video.src;
  video.dispatchEvent(new FakeEvent("loadeddata"));
  toggleFrames.click();
  const short = decoders().at(-1)!;
  short.duration = 0.003;
  short.dispatchEvent(new FakeEvent("loadeddata"));
  for (let i = 0; i < 3; i++) short.dispatchEvent(new FakeEvent("seeked"));
  assert.equal(frames.children.length, 3);
  assert.match(frames.querySelector("button")!.getAttribute("aria-label")!, /Přejít na čas/);
  toggleFrames.click();
  toggleFrames.click();
  const closing = decoders().at(-1)!;
  events.dispatchEvent(new FakeEvent("pagehide"));
  assert.equal(closing.src, "");
  assert.equal(frames.children.length, 0);
  assert.equal(resolveObjectURL(lastUrl), undefined);
  assert.equal(video.src, "");
  assert.equal(byId("clear-drafts").disabled, false);
  byId("clear-drafts").click();
  assert.equal(byId("clear-drafts").classList.contains("is-armed"), true);
  byId("clear-drafts").click();
  await waitFor(() => byId("record-library").hidden, "clear with no screenshots");
  assert.equal((await loadRecordingStore(storage)).recordings.length, 0);
  assert.equal(await mediaStore.get(saved.draft_id), null);
  void detachListeners;
});

import test from "node:test";
import assert from "node:assert/strict";
import { newUuidV7 } from "@atrium/annotations";
import { createRouter } from "../src/lib/router.ts";
import { MSG } from "../src/lib/messages.ts";
import { recoverMedia } from "../src/lib/media-cleanup.ts";
import { loadConfig, saveConfig } from "../src/lib/config.ts";
import {
  MemoryRecordingMediaStore,
  RECORDINGS_STORAGE_KEY,
  RECORDING_SESSION_STORAGE_KEY,
  loadRecordingStore,
  persistRecordingStore,
  upsertRecordingItem,
  emptyRecordingStore,
  type TraceDraft,
} from "../src/lib/recording-drafts.ts";
import {
  buildOfflineBundle,
  loadQueueStore,
  loadReceiptStore,
  parseOfflineBundle,
  serializeOfflineBundle,
} from "../src/lib/offline.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { RecordingManager } from "../src/background/recording.ts";
import { BASE_DATE, BASE_TIME, IDS, OTHER_PAT, VALID_PAT, call, expectOk, validAuthMe, validViewport } from "./helpers.ts";

function jsonResponse(body: unknown, status = 200, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json", ...headers },
  });
}

function b64(text: string): string {
  return Buffer.from(text, "utf8").toString("base64");
}

const TRACE_TOKEN = `atr_pat_${"T".repeat(43)}`;
const JWT = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2ln";

interface FetchCall {
  url: string;
  init: RequestInit;
  form?: FormData;
}

function createHarness(intercept?: (call: FetchCall) => Promise<Response> | undefined) {
  const storage = createMemoryStorage();
  const sessionStorage = createMemoryStorage();
  const mediaStore = new MemoryRecordingMediaStore();
  const calls = {
    fetch: [] as FetchCall[],
    offscreenSends: [] as unknown[],
    debuggerAttach: [] as Array<{ tabId: number }>,
    debuggerDetach: [] as Array<{ tabId: number }>,
    permissionsRequest: [] as Array<{ permissions?: string[] }>,
    permissionsRemoved: [] as Array<{ permissions?: string[] }>,
  };
  let nowMs = BASE_DATE.getTime();
  let idCounter = 0;
  let detachListeners: Array<(source: { tabId?: number }, reason: string) => void> = [];
  let eventListeners: Array<(source: { tabId?: number }, method: string, params?: unknown) => void> = [];
  let tab = { id: 7, windowId: 3, url: "https://example.test/checkout", title: "Checkout" };
  let fetchMode: "normal" | "offline" | "error" = "normal";
  let errorToReturn: { status: number; body: unknown; headers?: Record<string, string> } | null = null;
  let initResponse: Record<string, unknown> = {
    max_metadata_bytes: 2 * 1024 * 1024,
    max_image_bytes: 25 * 1024 * 1024,
    max_video_bytes: 500 * 1024 * 1024,
    max_trace_bytes: 5 * 1024 * 1024,
    max_media_bytes_for_kind: 500 * 1024 * 1024,
    max_dimension: 16_384,
    max_pixels: 64_000_000,
    max_duration_ms: 3_600_000,
    max_fps: 240,
    max_frame_count: 3_600_000,
    max_annotations: 500,
    max_text_chars: 4000,
    max_trace_entries: 10_000,
    allowed_media_mimes: ["video/webm", "video/mp4"],
    allowed_trace_mimes: ["application/json"],
  };
  const successResponse = (_url: string, _init: RequestInit, _form?: FormData): Response =>
    jsonResponse(
      {
        capture: { id: IDS.capture, kind: JSON.parse(String(_form?.get("metadata"))).kind },
        round: { id: IDS.round, round_number: 1 },
        uploaded_parts: [],
      },
      201,
    );
  let lastForm: FormData | undefined;
  const fetchImpl = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.toString() : input.url;
    const requestInit = init ?? {};
    let form: FormData | undefined;
    if (typeof requestInit.body === "object" && requestInit.body instanceof FormData) {
      form = requestInit.body;
      lastForm = form;
    }
    calls.fetch.push({ url, init: requestInit, ...(form ? { form } : {}) });
    const intercepted = intercept?.(calls.fetch.at(-1)!);
    if (intercepted) return intercepted;
    if (url.endsWith("/health/live")) return jsonResponse({ status: "ok", server_time: BASE_TIME });
    if (url.endsWith("/api/v1/auth/me")) return jsonResponse(validAuthMe());
    if (url.endsWith("/api/v1/projects?limit=50")) {
      return jsonResponse({ items: [{ id: IDS.project, name: "Atrium", role: "member" }] });
    }
    if (url.endsWith("/captures/uploads")) {
      if (fetchMode === "offline") throw new TypeError("offline");
      if (errorToReturn) return jsonResponse(errorToReturn.body, errorToReturn.status, errorToReturn.headers);
      return jsonResponse(initResponse);
    }
    if (url.endsWith(`/api/v1/projects/${IDS.project}/captures`)) {
      if (fetchMode === "offline") throw new TypeError("offline");
      if (errorToReturn) return jsonResponse(errorToReturn.body, errorToReturn.status, errorToReturn.headers);
      return successResponse(url, requestInit, form);
    }
    return jsonResponse({ error: { code: "not_found", message: "no route" } }, 404);
  }) as typeof fetch;

  const tabCapture = { getMediaStreamId: async () => "stream-id" };
  const manager = new RecordingManager({
    storage,
    sessionStorage,
    mediaStore,
    now: () => nowMs,
    newId: () => {
      idCounter += 1;
      return newUuidV7(BASE_DATE.getTime() + idCounter * 1000);
    },
    permissions: {
      contains: async () => true,
      request: async (query) => {
        calls.permissionsRequest.push(query);
        return true;
      },
      remove: async query => {
        calls.permissionsRemoved.push(query);
        return true;
      },
    },
    offscreen: {
      ensureDocument: async () => {},
      closeDocument: async () => {},
      hasDocument: async () => true,
      send: async (message) => {
        calls.offscreenSends.push(message);
        return { ok: true, captureStopped: (message as { type: string }).type === MSG.offscreenRecordingStop };
      },
    },
    tabCapture,
    debugger: {
      attach: async (target) => {
        calls.debuggerAttach.push(target);
      },
      detach: async (target) => {
        calls.debuggerDetach.push(target);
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
  const restart = () => createRouter({
    storage,
    sessionStorage,
    now: () => new Date(nowMs),
    newId: () => newUuidV7(1_700_000_000_000 + calls.fetch.length + 7),
    fetchImpl,
    getActiveTab: async () => ({ ...tab }),
    captureVisibleTab: async () => "data:image/png;base64,AA==",
    readViewport: async () => validViewport(),
    injectOverlayHost: async () => {},
    sendToTab: async () => {},
    recording: manager,
  });
  const router = restart();
  return {
    restart,
    router,
    manager,
    storage,
    sessionStorage,
    mediaStore,
    tabCapture,
    calls,
    setNow(value: number) {
      nowMs = value;
    },
    setTab(value: Partial<typeof tab>) {
      tab = { ...tab, ...value };
    },
    setFetchMode(mode: "normal" | "offline" | "error") {
      fetchMode = mode;
    },
    setError(error: { status: number; body: unknown; headers?: Record<string, string> } | null) {
      errorToReturn = error;
    },
    setInitResponse(value: Record<string, unknown>) {
      initResponse = { ...initResponse, ...value };
    },
    get lastForm() {
      return lastForm;
    },
    emitDebuggerEvent(method: string, params?: unknown) {
      for (const listener of eventListeners) listener({ tabId: tab.id }, method, params);
    },
    emitDebuggerDetach(reason: string) {
      for (const listener of detachListeners) listener({ tabId: tab.id }, reason);
    },
    async connect() {
      await saveConfig(
        {
          server_url: "https://atrium.test",
          token: VALID_PAT,
          connected: true,
          connected_at: BASE_TIME,
          project_id: IDS.project,
          profile: { account_id: IDS.user, display_name: "Operator", email: null,
            scopes: ["capture:write", "task:read", "task:write"], read_only: false },
          projects: [{ id: IDS.project, name: "Atrium", role: "member" }],
        },
        storage,
      );
    },
  };
}

type Harness = ReturnType<typeof createHarness>;
const cleanupKey = "atrium.media.cleanup.v1";

for (const type of [MSG.apiSubmitRecording, MSG.draftClearAll, MSG.recordingDelete]) {
  test(`${type}: failed media deletion leaves durable work in the metadata commit`, async () => {
    const h = createHarness();
    await h.connect();
    const recordingId = await startVideo(h);
    await completeVideo(h, recordingId);
    const remove = h.mediaStore.delete.bind(h.mediaStore);
    const set = h.storage.set;
    let atomic = false;
    h.storage.set = async values => {
      if (RECORDINGS_STORAGE_KEY in values && cleanupKey in values) atomic = true;
      await set(values);
    };
    h.mediaStore.delete = async () => { throw new Error("IDB unavailable"); };
    const reply = await call(h.router, { type, recordingId });
    assert.equal(reply.ok, type === MSG.apiSubmitRecording);
    assert.equal((await loadRecordingStore(h.storage)).recordings.length, 0);
    assert.equal((await loadQueueStore(h.storage)).items.length, 0);
    assert.equal((await loadReceiptStore(h.storage)).receipts.length, Number(type === MSG.apiSubmitRecording));
    assert.ok(JSON.stringify(await h.storage.get(cleanupKey)).includes(recordingId));
    assert.ok(atomic);
    await recoverMedia(h.storage, h.mediaStore, h.sessionStorage);
    assert.ok(await h.mediaStore.get(recordingId));
    h.mediaStore.delete = remove;
    await recoverMedia(h.storage, h.mediaStore, h.sessionStorage);
    await recoverMedia(h.storage, h.mediaStore, h.sessionStorage);
    assert.equal(await h.mediaStore.get(recordingId), null);
    assert.deepEqual((await h.storage.get(cleanupKey))[cleanupKey], []);
    expectOk(await call(h.restart(), { type: MSG.apiProcessQueue, retryAll: true }));
    assert.equal(h.calls.fetch.filter(c => c.form).length, Number(type === MSG.apiSubmitRecording));
  });
}

test("single delete leaves imported IDs alone and keeps the draft on a failed metadata commit", async () => {
  const h = createHarness();
  const recordingId = await startVideo(h);
  await completeVideo(h, recordingId);
  const saved = await loadRecordingStore(h.storage);
  const set = h.storage.set;
  h.storage.set = async values => {
    if (RECORDINGS_STORAGE_KEY in values) throw new Error("Quota exceeded");
    await set(values);
  };
  const request = { type: MSG.recordingDelete, recordingId };
  assert.equal((await call(h.router, request)).ok, false);
  h.storage.set = set;
  await recoverMedia(h.storage, h.mediaStore, h.sessionStorage);
  assert.deepEqual(await loadRecordingStore(h.storage), saved);
  assert.deepEqual(await h.storage.get(cleanupKey), {});
  assert.ok(await h.mediaStore.get(recordingId));
  for (const fields of [{ media_omitted: true }, { media_data_url: `data:video/webm;base64,${b64("abcdefghij")}` }]) {
    const imported = { ...saved.recordings[0]!, ...fields };
    delete imported.media_revision;
    await persistRecordingStore(upsertRecordingItem(emptyRecordingStore(), imported), h.storage);
    expectOk(await call(h.router, request));
    await recoverMedia(h.storage, h.mediaStore, h.sessionStorage);
    assert.equal(await (await h.mediaStore.get(recordingId))?.text(), "0123456789");
    assert.deepEqual(await h.storage.get(cleanupKey), {});
  }
});

test("recovery defers while the recording index or session is unsafe, and respects reused keys", async () => {
  const h = createHarness();
  await h.connect();
  const recordingId = await startVideo(h);
  await completeVideo(h, recordingId);
  const saved = await loadRecordingStore(h.storage);
  const remove = h.mediaStore.delete.bind(h.mediaStore);
  h.mediaStore.delete = async () => { throw new Error("IDB unavailable"); };
  expectOk(await call(h.router, { type: MSG.apiSubmitRecording, recordingId }));
  h.mediaStore.delete = remove;
  const recover = () => recoverMedia(h.storage, h.mediaStore, h.sessionStorage);
  for (const index of [saved, { ...saved, recordings: [{ draft_id: recordingId }] }, { schema_version: 2 }]) {
    await h.storage.set({ [RECORDINGS_STORAGE_KEY]: index });
    await recover();
    assert.ok(await h.mediaStore.get(recordingId));
  }
  await persistRecordingStore(emptyRecordingStore(), h.storage);
  await h.sessionStorage.set({ [RECORDING_SESSION_STORAGE_KEY]: { media_key: recordingId } });
  await recover();
  assert.ok(await h.mediaStore.get(recordingId));
  await h.sessionStorage.remove!(RECORDING_SESSION_STORAGE_KEY);
  const replacement = new Blob(["abcdefghij"], { type: "video/webm" });
  await h.mediaStore.put(recordingId, replacement);
  await h.mediaStore.appendChunk(IDS.draft, replacement);
  await recover();
  assert.equal(await (await h.mediaStore.get(recordingId))?.text(), "abcdefghij");
  assert.equal(await (await h.mediaStore.get(IDS.draft))?.text(), "abcdefghij");
  assert.deepEqual((await h.storage.get(cleanupKey))[cleanupKey], []);
});

test("Clear all skips imported video IDs and still cleans later entries after a failed delete", async () => {
  const h = createHarness();
  const first = await startVideo(h);
  await completeVideo(h, first);
  const second = await startVideo(h);
  await completeVideo(h, second);
  const store = await loadRecordingStore(h.storage);
  const imported = { ...store.recordings[0]!, draft_id: IDS.draft, media_omitted: true };
  delete imported.media_revision;
  await persistRecordingStore(upsertRecordingItem(store, imported), h.storage);
  const chunk = new Blob(["0123456789"], { type: "video/webm" });
  await h.mediaStore.appendChunk(IDS.draft, chunk);
  const remove = h.mediaStore.delete.bind(h.mediaStore);
  h.mediaStore.delete = async (id, revision) => {
    if (id === second) throw new Error("IDB unavailable");
    await remove(id, revision);
  };
  assert.equal((await call(h.router, { type: MSG.draftClearAll })).ok, false);
  assert.equal(await h.mediaStore.get(first), null);
  assert.ok(await h.mediaStore.get(second));
  assert.ok(await h.mediaStore.get(IDS.draft));
  h.mediaStore.delete = remove;
  await h.mediaStore.appendChunk(second, chunk);
  await recoverMedia(h.storage, h.mediaStore, h.sessionStorage);
  assert.equal(h.mediaStore.size(second), 20);
  assert.equal(h.mediaStore.size(IDS.draft), 10);
});
const target = { id: 7, windowId: 3, origin: "https://example.test" };

test("an abandoned confirmation releases offscreen without interrupting another panel's video", async () => {
  const h = createHarness();
  await h.manager.handlePanelClosed();
  assert.deepEqual(h.calls.permissionsRemoved, [{ permissions: ["offscreen"] }]);
  const id = await startVideo(h);
  expectOk(await call(h.router, { type: MSG.recordingReleaseUnused }));
  assert.equal(h.calls.permissionsRemoved.length, 1);
  assert.equal((await h.manager.activeSession())?.recording_id, id);
  await h.manager.handlePanelClosed();
  assert.equal(h.calls.permissionsRemoved.length, 2);
  assert.equal(await h.manager.activeSession(), null);
});

test("video and debugger consent cannot cross tabs, windows or origins", async () => {
  for (const type of [MSG.recordingStart, MSG.traceStart]) {
    for (const selected of [undefined, { ...target, id: 9 }, { ...target, windowId: 5 },
      { ...target, origin: "https://other.example.test" }]) {
      const h = createHarness();
      const result = await call(h.router, { type, userInitiated: true, target: selected, attachTrace: true });
      assert.equal(result.ok, false);
      if (!result.ok) assert.equal(result.error.code, "consent_required");
      assert.equal(h.calls.debuggerAttach.length, 0);
      assert.equal(h.calls.offscreenSends.length, 0);
      assert.equal(await h.manager.activeSession(), null);
    }
  }
});

async function startVideo(h: Harness, options: { attachTrace?: boolean } = {}): Promise<string> {
  const started = expectOk(
    await call<{ status: { recording_id: string } }>(h.router, {
      type: MSG.recordingStart,
      target,
      userInitiated: true,
      attachTrace: options.attachTrace === true,
    }),
  );
  const recordingId = started.status.recording_id;
  assert.ok(recordingId);
  h.setNow(BASE_DATE.getTime() + 500);
  expectOk(
    await call(h.router, {
      type: MSG.recordingChunk,
      recordingId,
      seq: 1,
      mime: "video/webm",
      data_base64: b64("0123456789"),
    }),
  );
  return recordingId;
}

async function completeVideo(h: Harness, recordingId: string, overrides: Record<string, unknown> = {}) {
  expectOk(
    await call(h.router, {
      type: MSG.recordingStop,
      recordingId,
      kind: "video",
    }),
  );
  return expectOk(
    await call<{ status: { state: string; draft_id: string } }>(h.router, {
      type: MSG.recordingCompleteEvent,
      recordingId,
      media_revision: await h.manager.mediaStore.revision(recordingId),
      size_bytes: 10,
      chunks: 1,
      mime: "video/webm",
      width: 1280,
      height: 720,
      duration_ms: 2_000,
      playback_ms: 2_000,
      stop_reason: "user",
      truncated: false,
      warnings: [],
      ...overrides,
    }),
  );
}

for (const type of [MSG.recordingStop, MSG.traceStop, MSG.recordingCancel]) {
  test(`${type} only applies to the recording displayed in that panel`, async () => {
    const h = createHarness();
    const old = await startVideo(h);
    expectOk(await call(h.router, { type: MSG.recordingCancel, recordingId: old }));
    const id = type === MSG.traceStop
      ? expectOk(await call<{ status: { recording_id: string } }>(
          h.router, { type: MSG.traceStart, target, userInitiated: true },
        )).status.recording_id
      : await startVideo(h, { attachTrace: true });
    const active = await h.manager.activeSession();
    assert.equal(active?.recording_id, id);
    assert.notEqual(id, old);
    const before = h.calls.offscreenSends.length;
    for (const recordingId of [old, undefined, ""]) {
      const stale = await call(h.router, { type, recordingId });
      assert.equal(stale.ok, false);
      if (!stale.ok) assert.equal(stale.error.code, recordingId === old ? "recording_changed" : "validation_failed");
      assert.deepEqual(await h.manager.activeSession(), active);
      assert.equal((await h.manager.getStatus()).state, "recording");
      assert.equal(h.calls.offscreenSends.length, before);
      assert.equal(h.calls.debuggerDetach.length, 0);
      assert.deepEqual(await loadRecordingStore(h.storage), emptyRecordingStore());
      if (type !== MSG.traceStop) assert.equal(h.mediaStore.size(id), 10);
    }
    expectOk(await call(h.router, { type, recordingId: id }));
    assert.equal(h.calls.debuggerDetach.length, 1);
    if (type === MSG.traceStop) assert.equal((await loadRecordingStore(h.storage)).traces[0]?.draft_id, id);
    if (type === MSG.recordingCancel) assert.equal(h.mediaStore.size(id), 0);
    if (type === MSG.recordingStop) assert.equal((await h.manager.getStatus()).state, "processing");
  });
}

test("clearing saved drafts cannot cancel a video, discard a final transfer or close a trace", async () => {
  const h = createHarness();
  const saved = await startVideo(h);
  await completeVideo(h, saved);
  const drafts = await loadRecordingStore(h.storage);
  const id = await startVideo(h);
  for (const step of ["recording", "processing", "trace"]) {
    if (step === "processing") expectOk(await call(h.router, { type: MSG.recordingStop, recordingId: id }));
    if (step === "trace") {
      expectOk(await call(h.router, { type: MSG.recordingCancel, recordingId: id }));
      expectOk(await call(h.router, { type: MSG.traceStart, target, userInitiated: true }));
    }
    const active = await h.manager.activeSession();
    const result = await call(h.router, { type: MSG.draftClearAll });
    assert.equal(result.ok, false);
    if (!result.ok) assert.equal(result.error.code, "already_recording");
    assert.deepEqual(await h.manager.activeSession(), active);
    assert.deepEqual(await loadRecordingStore(h.storage), drafts);
    assert.equal(h.mediaStore.size(saved), 10);
    if (step !== "trace") assert.equal(h.mediaStore.size(id), 10);
  }
});

for (const type of [MSG.recordingSetDestination, MSG.apiSubmitRecording]) {
  test(`${type}: a delayed click cannot replace a different saved video task or touch its queue`, async () => {
    const h = createHarness();
    await h.connect();
    const recordingId = await startVideo(h);
    await completeVideo(h, recordingId);
    expectOk(await call(h.router, {
      type: MSG.recordingSetDestination, recordingId, projectId: IDS.project, taskId: IDS.task,
    }));
    const before = await loadRecordingStore(h.storage);
    const requests = h.calls.fetch.length;
    const result = await call(h.router, {
      type, recordingId, projectId: IDS.project, taskId: null,
      expectedDestination: { kind: "video", projectId: IDS.project, taskId: null },
    });
    assert.equal(result.ok, false);
    if (!result.ok) assert.equal(result.error.code, "upload_changed");
    assert.deepEqual(await loadRecordingStore(h.storage), before);
    assert.equal(h.calls.fetch.length, requests);
    assert.equal(h.mediaStore.size(recordingId), 10);
    assert.deepEqual((await loadQueueStore(h.storage)).items, []);
  });
}

test("the verified media revision survives edits and is private to the local draft", async () => {
  const h = createHarness();
  await h.connect();
  const recordingId = await startVideo(h);
  const revision = await h.mediaStore.revision(recordingId);
  assert.ok(revision);
  await completeVideo(h, recordingId);
  const restarted = h.restart();
  expectOk(await call(restarted, { type: MSG.recordingSetSummary, recordingId, summary: "Review this clip" }));
  const saved = (await loadRecordingStore(h.storage)).recordings[0]!;
  assert.equal(saved.media_revision, revision);
  assert.equal(saved.summary, "Review this clip");
  const { json } = expectOk(await call<{ json: string }>(restarted, { type: MSG.draftExportBundle }));
  assert.doesNotMatch(json, /media_revision/);
  assert.ok(!json.includes(revision));
  assert.ok(parseOfflineBundle(json).recordings?.[0]?.media_data_url);
  expectOk(await call(restarted, { type: MSG.apiSubmitRecording, recordingId }));
  assert.doesNotMatch(String(h.lastForm!.get("metadata")), /media_revision/);
  assert.equal(await (h.lastForm!.get("media") as Blob).text(), "0123456789");
});

for (const type of [MSG.apiSubmitRecording, MSG.recordingDelete, MSG.draftClearAll]) {
  test(`${type}: a saved video never owns a replacement with the same length and type`, async () => {
    const h = createHarness();
    await h.connect();
    const recordingId = await startVideo(h);
    await completeVideo(h, recordingId);
    const saved = await loadRecordingStore(h.storage);
    const next = new Blob(["abcdefghij"], { type: "video/webm" });
    await h.mediaStore.put(recordingId, next);
    const revision = await h.mediaStore.revision(recordingId);
    const router = h.restart();
    const res = await call(router, { type, recordingId });
    if (type === MSG.apiSubmitRecording) {
      assert.equal(res.ok, false);
      assert.equal(h.calls.fetch.length, 0);
      assert.deepEqual(await loadRecordingStore(h.storage), saved);
      const { json, omitted } = expectOk(await call<{ json: string; omitted: number }>(router,
        { type: MSG.draftExportBundle }));
      assert.equal(omitted, 1);
      assert.equal(parseOfflineBundle(json).recordings![0]!.media_omitted, true);
      assert.ok(!json.includes(b64("abcdefghij")));
    } else {
      expectOk(res);
      assert.equal((await loadRecordingStore(h.storage)).recordings.length, 0);
    }
    await recoverMedia(h.storage, h.mediaStore, h.sessionStorage);
    assert.equal(await h.mediaStore.revision(recordingId), revision);
    assert.equal(await (await h.mediaStore.get(recordingId))?.text(), "abcdefghij");
    assert.equal((await loadQueueStore(h.storage)).items.length, 0);
    assert.equal((await loadReceiptStore(h.storage)).receipts.length, 0);
  });
}

test("a replacement during the limits request blocks the POST and parks the retry", async () => {
  const h = createHarness(({ url }) => {
    if (!url.endsWith("/captures/uploads")) return;
    return h.mediaStore.put(id, new Blob(["abcdefghij"], { type: "video/webm" })).then(() => jsonResponse({
      max_metadata_bytes: 2_000_000, max_image_bytes: 25_000_000, max_video_bytes: 500_000_000,
      max_media_bytes_for_kind: 500_000_000, max_trace_bytes: 5_000_000, max_dimension: 16_384,
      max_pixels: 64_000_000, max_duration_ms: 3_600_000, max_fps: 240, max_frame_count: 3_600_000,
      max_annotations: 500, max_text_chars: 4000, max_trace_entries: 10_000,
      allowed_media_mimes: ["video/webm"], allowed_trace_mimes: ["application/json"],
    }));
  });
  await h.connect();
  const id = await startVideo(h);
  await completeVideo(h, id);
  assert.equal((await call(h.router, { type: MSG.apiSubmitRecording, recordingId: id })).ok, false);
  assert.ok(!h.calls.fetch.some(row => row.form));
  assert.equal((await loadQueueStore(h.storage)).items[0]?.hold, "missing");
  assert.equal((await loadRecordingStore(h.storage)).recordings[0]?.draft_id, id);
  assert.equal(await (await h.mediaStore.get(id))?.text(), "abcdefghij");
});

async function trace(h: Harness) {
  const { status } = expectOk(await call<{ status: { recording_id: string } }>(h.router,
    { type: MSG.traceStart, target, userInitiated: true }));
  return status.recording_id;
}

for (const kind of ["trace", "video"] as const) {
  test(`offline import reserves the active ${kind} slot until completion`, async () => {
    const h = createHarness();
    const start = () => kind === "video" ? startVideo(h) : trace(h);
    const stop = async (id: string) => kind === "video" ? (await completeVideo(h, id)).status :
      await h.manager.stopTrace();
    const list = async () => (await loadRecordingStore(h.storage))[kind === "video" ? "recordings" : "traces"];
    const max = kind === "video" ? 3 : 5;
    const first = await start();
    await stop(first);
    const { json } = expectOk(await call<{ json: string }>(h.router, { type: MSG.draftExportBundle }));
    const exported = parseOfflineBundle(json);
    const item = (exported.recordings ?? exported.traces)![0]!;
    const add = (id: string) => call(h.router, {
      type: MSG.draftImportBundle,
      json: serializeOfflineBundle(buildOfflineBundle([], { recordings: [{ ...item, draft_id: id }] })),
    });
    const active = await start();
    for (let index = 1; index < max - 1; index++) expectOk(await add(newUuidV7()));
    const before = await list();
    assert.equal(before.length, max - 1);
    const result = await add(newUuidV7());
    assert.equal(!result.ok && result.error.code, "import_conflict");
    assert.deepEqual(await list(), before);
    assert.equal((await stop(active)).state, "ready");
    assert.deepEqual((await list()).map(entry => entry.draft_id), [active, ...before.map(entry => entry.draft_id)]);
    if (kind === "video") assert.equal(await (await h.mediaStore.get(active))?.text(), "0123456789");
  });
}

test("import cannot claim an in-flight ID across draft kinds, even with free slots", async () => {
  const h = createHarness();
  await h.manager.startTrace({ tab: { ...target, url: target.origin }, userInitiated: true });
  await h.manager.stopTrace();
  const saved = (await loadRecordingStore(h.storage)).traces[0]!;
  const id = await startVideo(h);
  const json = serializeOfflineBundle(buildOfflineBundle([], { recordings: [{ ...saved, draft_id: id }] }));
  const reply = await call(h.router, { type: MSG.draftImportBundle, json });
  assert.equal(!reply.ok && reply.error.code, "import_conflict");
  assert.equal((await completeVideo(h, id)).status.state, "ready");
  assert.deepEqual((await loadRecordingStore(h.storage)).traces, [saved]);
});

test("import during video startup waits for the reservation and cancel releases exactly one slot", async () => {
  const h = createHarness();
  for (let i = 0; i < 2; i++) await completeVideo(h, await startVideo(h));
  const before = await loadRecordingStore(h.storage);
  const incoming = { ...before.recordings[0]!, draft_id: IDS.capture, media_omitted: true };
  delete incoming.media_revision;
  const json = serializeOfflineBundle(buildOfflineBundle([], { recordings: [incoming] }));
  const entered = deferred<void>();
  const granted = deferred<string>();
  h.tabCapture.getMediaStreamId = () => {
    entered.resolve();
    return granted.promise;
  };
  const opening = startVideo(h);
  await entered.promise;
  const add = () => call(h.router, { type: MSG.draftImportBundle, json });
  const pending = add();
  // Both messages are scheduled, but the start has not stored the new session yet.
  await new Promise<void>(resolve => setImmediate(resolve));
  granted.resolve("stream-id");
  const [id, reply] = await Promise.all([opening, pending]);
  assert.equal(!reply.ok && reply.error.code, "import_conflict");
  assert.deepEqual(await loadRecordingStore(h.storage), before);
  assert.equal((await h.manager.cancelRecording()).state, "idle");
  assert.equal(await h.mediaStore.get(id), null);
  expectOk(await add());
  assert.deepEqual((await loadRecordingStore(h.storage)).recordings.map(item => item.draft_id),
    [incoming.draft_id, ...before.recordings.map(item => item.draft_id)]);
});

test("router recording control requires explicit click/consent and manages persisted video drafts", async () => {
  const h = createHarness();
  await h.connect();
  const denied = await call(h.router, {
    type: MSG.recordingStart,
    userInitiated: false,
  });
  assert.equal(denied.ok, false);
  if (!denied.ok) {
    assert.equal(denied.error.code, "consent_required");
    assert.equal(denied.error.status, 422);
  }
  const recordingId = await startVideo(h);
  const status = expectOk(
    await call<{ status: { state: string; kind: string; debugger_active: boolean } }>(h.router, {
      type: MSG.recordingStatusGet,
    }),
  );
  assert.equal(status.status.state, "recording");
  assert.equal(status.status.kind, "video");
  assert.equal(status.status.debugger_active, false);
  const listBefore = expectOk(
    await call<{ store: { recordings: unknown[]; traces: unknown[] } }>(h.router, { type: MSG.recordingList }),
  );
  assert.equal(listBefore.store.recordings.length, 0);

  const ready = await completeVideo(h, recordingId);
  assert.equal(ready.status.state, "ready");
  assert.equal(ready.status.draft_id, recordingId);
  const store = expectOk(
    await call<{ store: { recordings: Array<{ draft_id: string; kind: string; trace?: unknown }> } }>(h.router, {
      type: MSG.recordingList,
    }),
  );
  assert.equal(store.store.recordings.length, 1);
  assert.equal(store.store.recordings[0]!.draft_id, recordingId);
  assert.equal(store.store.recordings[0]!.kind, "video");

  // Add a valid timecoded annotation through the router; invalid times are rejected typed.
  const badAnnotation = {
    id: IDS.user,
    type: "rectangle",
    x: 0.1,
    y: 0.1,
    width: 0.2,
    height: 0.2,
    style: { color: "#f43f5e", stroke_width: 0.003, opacity: 1 },
  };
  const invalid = await call(h.router, {
    type: MSG.recordingSetAnnotations,
    recordingId,
    annotations: [badAnnotation],
  });
  assert.equal(invalid.ok, false);
  if (!invalid.ok) {
    assert.equal(invalid.error.code, "validation_failed");
    assert.equal(invalid.error.status, 422);
  }

  const marker = {
    id: newUuidV7(1_700_000_000_001),
    type: "pin",
    x: 0.5,
    y: 0.5,
    number: 1,
    style: { color: "#f43f5e", stroke_width: 0.003, opacity: 1 },
    time: { at_ms: 1_000 },
    note: `marker note ${VALID_PAT}`,
  };
  const annotated = expectOk(
    await call<{ draft: { annotations: Array<{ id: string; time: unknown }> } }>(h.router, {
      type: MSG.recordingSetAnnotations,
      recordingId,
      annotations: [marker],
    }),
  );
  assert.equal(annotated.draft.annotations.length, 1);
  assert.deepEqual(annotated.draft.annotations[0]!.time, { at_ms: 1_000 });
  const withNote = expectOk(
    await call<{ draft: { summary: string; annotations: Array<{ note?: string }> } }>(h.router, {
      type: MSG.recordingUpdateNote,
      recordingId,
      annotationId: marker.id,
      note: `saved note ${VALID_PAT}`,
    }),
  );
  assert.equal(withNote.draft.annotations[0]!.note?.includes(VALID_PAT), false);
  const withSummary = expectOk(
    await call<{ draft: { summary: string } }>(h.router, {
      type: MSG.recordingSetSummary,
      recordingId,
      summary: `summary ${OTHER_PAT}`,
    }),
  );
  assert.equal(withSummary.draft.summary.includes(OTHER_PAT), false);
  const destination = expectOk(
    await call<{ draft: { task_id: string | null; project_id: string | null } }>(h.router, {
      type: MSG.recordingSetDestination,
      recordingId,
      projectId: IDS.project,
      taskId: IDS.task,
    }),
  );
  assert.equal(destination.draft.task_id, IDS.task);
  assert.equal(destination.draft.project_id, IDS.project);
  const fetched = expectOk(
    await call<{ draft: { draft_id: string } }>(h.router, {
      type: MSG.recordingGet,
      recordingId,
    }),
  );
  assert.equal(fetched.draft.draft_id, recordingId);
  const selected = expectOk(
    await call<{ store: { active_id: string } }>(h.router, {
      type: MSG.recordingSetActive,
      recordingId,
    }),
  );
  assert.equal(selected.store.active_id, recordingId);

  const deleted = expectOk(
    await call<{ store: { recordings: unknown[] } }>(h.router, {
      type: MSG.recordingDelete,
      recordingId,
    }),
  );
  assert.equal(deleted.store.recordings.length, 0);
  assert.equal(await h.mediaStore.get(recordingId), null);
});

test("queued videos stay private when a second panel connects a different installation", async () => {
  const h = createHarness();
  await h.connect();
  const recordingId = await startVideo(h);
  await completeVideo(h, recordingId);
  h.setFetchMode("offline");
  const response = await call(h.router, { type: MSG.apiSubmitRecording, recordingId });
  assert.equal(response.ok, false);
  const saved = await loadRecordingStore(h.storage);
  const queue = await loadQueueStore(h.storage);
  assert.equal(queue.items.length, 1);
  await saveConfig({ ...await loadConfig(h.storage), server_url: "https://atrium.test/other" }, h.storage);
  const { store } = expectOk(await call<{ store: typeof saved }>(h.router, { type: MSG.recordingList }));
  assert.equal(store.recordings.length, 0);
  assert.equal(store.active_id, null);
  for (const type of [MSG.recordingGet, MSG.recordingSetActive, MSG.recordingSetSummary, MSG.recordingDelete]) {
    const reply = await call(h.router, { type, recordingId, summary: "Not mine" });
    assert.equal(reply.ok, false, `blocked ${type}`);
  }
  assert.deepEqual(await loadQueueStore(h.storage), queue);
  assert.deepEqual(await loadRecordingStore(h.storage), saved);
  assert.ok(await h.mediaStore.get(recordingId));
});

test("video upload sends P5-02 multipart metadata+media+optional trace and records receipt", async () => {
  const h = createHarness(({ form }) => form ? Promise.resolve(jsonResponse({
    capture: { id: IDS.capture, kind: "video", media: {
      width: 1280, height: 720, duration_ms: 2000, fps: null, frame_count: null,
    } },
    round: { id: IDS.round },
  }, 201)) : undefined);
  h.setInitResponse({ max_fps: 1, max_frame_count: 1 });
  await h.connect();
  const recordingId = await startVideo(h, { attachTrace: true });
  h.emitDebuggerEvent("Network.requestWillBeSent", {
    requestId: "req1",
    request: {
      method: "GET",
      url: `https://example.test/api?token=${TRACE_TOKEN}&page=1`,
      headers: { Authorization: `Bearer ${VALID_PAT}`, Cookie: "session=cookie-secret" },
    },
  });
  h.emitDebuggerEvent("Network.responseReceived", {
    requestId: "req1",
    response: { status: 200, headers: { "Set-Cookie": "session=cookie-secret" } },
  });
  h.manager.handleActionMessage({ type: MSG.traceAction, kind: "click", target: `button#pay ${TRACE_TOKEN}` }, 7);
  await completeVideo(h, recordingId);
  expectOk(
    await call(h.router, {
      type: MSG.recordingSetAnnotations,
      recordingId,
      annotations: [
        {
          id: newUuidV7(1_700_000_000_100),
          type: "pin",
          x: 0.5,
          y: 0.5,
          number: 1,
          style: { color: "#f43f5e", stroke_width: 0.003, opacity: 1 },
          time: { at_ms: 1_500 },
          note: `note ${VALID_PAT}`,
        },
      ],
    }),
  );
  const result = expectOk(
    await call<{ result: { capture_id: string; round_id: string }; receipt: { capture_id: string; draft_id: string } }>(h.router, {
      type: MSG.apiSubmitRecording,
      recordingId,
      projectId: IDS.project,
      taskId: IDS.task,
    }),
  );
  assert.equal(result.result.capture_id, IDS.capture);
  assert.equal(result.result.round_id, IDS.round);
  assert.equal(result.receipt.draft_id, recordingId);
  assert.equal(result.receipt.capture_id, IDS.capture);
  const initCall = h.calls.fetch.find((entry) => entry.url.endsWith("/captures/uploads"));
  assert.ok(initCall);
  const initBody = JSON.parse(String(initCall!.init.body)) as Record<string, unknown>;
  assert.equal(initBody.kind, "video");
  assert.equal(initBody.source, "extension");
  assert.equal(initBody.declared_size_bytes, 10);
  const submitCall = h.calls.fetch.find((entry) => entry.url.endsWith(`/projects/${IDS.project}/captures`));
  assert.ok(submitCall);
  assert.equal(submitCall!.init.method, "POST");
  const form = submitCall!.form!;
  assert.deepEqual([...form.keys()], ["metadata", "media", "trace"]);
  const metadata = JSON.parse(String(form.get("metadata"))) as Record<string, unknown>;
  assert.equal(metadata.schema_version, 1);
  assert.equal(metadata.kind, "video");
  assert.equal(metadata.source, "extension");
  assert.equal(metadata.source_client, "extension");
  assert.equal(metadata.task_id, IDS.task);
  assert.deepEqual(metadata.media, {
    width: 1280,
    height: 720,
    duration_ms: 2_000,
  });
  const metadataJson = JSON.stringify(metadata);
  for (const secret of [VALID_PAT, TRACE_TOKEN, "cookie-secret"]) {
    assert.equal(metadataJson.includes(secret), false, `metadata leaked ${secret}`);
  }
  const annotations = metadata.annotations as Array<{ note?: string; time?: unknown }>;
  assert.equal(annotations.length, 1);
  assert.equal(annotations[0]!.note?.includes(VALID_PAT), false);
  assert.deepEqual(annotations[0]!.time, { at_ms: 1_500 });
  const media = form.get("media") as File;
  assert.equal(media.name, "capture.webm");
  assert.equal(media.size, 10);
  const trace = form.get("trace") as File;
  assert.equal(trace.name, "trace.json");
  const traceJson = await trace.text();
  for (const secret of [VALID_PAT, TRACE_TOKEN, "cookie-secret"]) {
    assert.equal(traceJson.includes(secret), false, `trace part leaked ${secret}`);
  }
  assert.equal(traceJson.includes("page=1"), true);
  const headers = submitCall!.init.headers as Record<string, string>;
  assert.equal(headers.Authorization, `Bearer ${VALID_PAT}`);
  assert.ok(headers["Idempotency-Key"]);
  assert.equal((await loadRecordingStore(h.storage)).recordings.length, 0);
  assert.equal(await h.mediaStore.get(recordingId), null);
  assert.equal((await loadQueueStore(h.storage)).items.length, 0);
  const receipts = expectOk(await call<{ store: { receipts: Array<{ capture_id: string }> } }>(h.router, { type: MSG.receiptList }));
  assert.equal(receipts.store.receipts[0]!.capture_id, IDS.capture);
});

test("trace-only capture uploads metadata+trace part with scrubbed JSON and typed draft", async () => {
  const h = createHarness();
  await h.connect();
  h.setTab({ url: `https://example.test/checkout?token=${VALID_PAT}` });
  const denied = await call(h.router, { type: MSG.traceStart, userInitiated: false });
  assert.equal(denied.ok, false);
  if (!denied.ok) assert.equal(denied.error.code, "consent_required");
  const started = expectOk(
    await call<{ status: { kind: string; recording_id: string } }>(h.router, {
      type: MSG.traceStart,
      target,
      userInitiated: true,
    }),
  );
  assert.equal(started.status.kind, "trace");
  assert.deepEqual(h.calls.debuggerAttach, [{ tabId: 7 }]);
  h.emitDebuggerEvent("Network.requestWillBeSent", {
    requestId: "r1",
    request: {
      method: "POST",
      url: `https://example.test/pay?access_token=${TRACE_TOKEN}&x=1#frag`,
      headers: { Cookie: "session=cookie-secret" },
      postData: "password=hunter2",
    },
  });
  h.emitDebuggerEvent("Runtime.consoleAPICalled", {
    type: "error",
    args: [{ value: `failed ${OTHER_PAT} ${JWT}` }],
  });
  await call(h.router, {
    type: MSG.traceAction,
    tabId: 7,
    kind: "key",
    target: "input#card",
  });
  await call(h.router, {
    type: MSG.traceAction,
    tabId: 7,
    kind: "click",
    target: `button#pay ${TRACE_TOKEN}`,
  });
  const stopped = expectOk(
    await call<{ status: { state: string; draft_id: string } }>(h.router, {
      type: MSG.traceStop, recordingId: started.status.recording_id,
    }),
  );
  assert.equal(stopped.status.state, "ready");
  const recordingId = stopped.status.draft_id;
  const store = await loadRecordingStore(h.storage);
  assert.equal(store.traces.length, 1);
  assert.deepEqual(h.calls.debuggerDetach, [{ tabId: 7 }]);
  const timeout = expectOk(
    await call<{ result: { capture_id: string }; receipt: { capture_id: string } }>(h.router, {
      type: MSG.apiSubmitRecording,
      recordingId,
      projectId: IDS.project,
    }),
  );
  assert.equal(timeout.result.capture_id, IDS.capture);
  const submitCall = h.calls.fetch.find((entry) => entry.url.endsWith(`/projects/${IDS.project}/captures`));
  assert.ok(submitCall);
  const form = submitCall!.form!;
  assert.deepEqual([...form.keys()], ["metadata", "trace"]);
  const metadata = JSON.parse(String(form.get("metadata"))) as Record<string, unknown>;
  assert.equal(metadata.kind, "trace");
  assert.equal(metadata.source, "extension");
  assert.deepEqual(metadata.media, { width: 1440, height: 900 });
  assert.equal("duration_ms" in (metadata.media as Record<string, unknown>), false);
  const traceFile = form.get("trace") as File;
  assert.equal(traceFile.name, "trace.json");
  const traceText = await traceFile.text();
  for (const secret of [VALID_PAT, OTHER_PAT, TRACE_TOKEN, JWT, "cookie-secret", "hunter2", "input#card"]) {
    assert.equal(traceText.includes(secret), false, `uploaded trace leaked ${secret}`);
  }
  const traceDoc = JSON.parse(traceText) as {
    version: number;
    console: Array<{ level: string; message: string }>;
    network: Array<{ method: string; url: string; status?: number }>;
    actions: Array<{ kind: string; target?: string }>;
  };
  assert.equal(traceDoc.version, 1);
  assert.equal(traceDoc.network[0]!.method, "POST");
  assert.equal(traceDoc.network[0]!.url.includes("token"), false);
  assert.equal(traceDoc.actions.some((action) => action.kind === "key" && action.target !== undefined), false);
  assert.equal((await loadRecordingStore(h.storage)).traces.length, 0);
  assert.equal((await loadQueueStore(h.storage)).items.length, 0);
});

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>(complete => { resolve = complete; });
  return { promise, resolve };
}

test("cancel aborts stalled init, multipart or receipt; restart keeps media and requires explicit same-key retry", async () => {
  for (const phase of ["preparing", "sending", "confirming"]) {
    const entered = deferred<RequestInit>();
    const delayed = deferred<Response>();
    let block = true;
    const h = createHarness(({ url, init }) => {
      if (!block || !url.endsWith(phase === "preparing" ? "/captures/uploads" : "/captures")) return;
      if (phase === "confirming") {
        return Promise.resolve(new Response(new ReadableStream({ pull() { entered.resolve(init); } })));
      }
      entered.resolve(init);
      return delayed.promise;
    });
    await h.connect();
    const id = await startVideo(h);
    await completeVideo(h, id);
    const pending = call(h.router, { type: MSG.apiSubmitRecording, recordingId: id });
    const request = await entered.promise;
    try {
      const current = (await loadQueueStore(h.storage)).items[0]!;
      const inspect = { type: MSG.apiProcessQueue, inspect: true };
      const { uploads } = expectOk(await call<{ uploads: { draftId: string; phase: string; attemptId: string }[] }>(h.router, inspect));
      assert.equal(uploads[0]?.phase, phase);
      assert.equal(uploads[0]?.draftId, id);
      assert.ok(!JSON.stringify(uploads).includes(current.idempotency_key));
      const stop = { type: MSG.cancelUpload, draftId: id, attemptId: uploads[0]!.attemptId };
      assert.equal((await call(h.router, { ...stop, attemptId: IDS.task })).ok, false);
      const restarted = h.restart();
      assert.equal(expectOk(await call<{ processed: number }>(restarted, { type: MSG.apiProcessQueue })).processed, 0);
      expectOk(await call(h.router, stop));
      assert.equal(request.signal?.aborted, true);
      const response = await pending;
      assert.ok(!response.ok && response.error.code === "upload_cancelled");
      const cancelled = (await loadQueueStore(h.storage)).items[0]!;
      assert.equal(cancelled.hold, "cancelled");
      assert.equal(cancelled.idempotency_key, current.idempotency_key);
      assert.equal((await h.mediaStore.get(id))?.size, 10);
      assert.equal((await loadRecordingStore(h.storage)).recordings.length, 1);
      assert.equal((await loadReceiptStore(h.storage)).receipts.length, 0);
      for (const retryAll of [false, true]) {
        assert.equal(expectOk(await call<{ processed: number }>(restarted, { type: MSG.apiProcessQueue, retryAll })).processed, 0);
      }
      block = false;
      expectOk(await call(restarted, { type: MSG.apiProcessQueue, retryId: id, key: current.idempotency_key,
        attemptId: stop.attemptId }));
      assert.equal(new Headers(h.calls.fetch.at(-1)!.init.headers).get("Idempotency-Key"), current.idempotency_key);
      assert.equal((await loadReceiptStore(h.storage)).receipts.length, 1);
      assert.equal((await loadQueueStore(h.storage)).items.length, 0);
    } finally {
      delayed.resolve(jsonResponse({}));
    }
  }
});

async function seedVideo(h: Harness, stats: { fps?: number; frame_count?: number }) {
  await h.connect();
  await h.mediaStore.put(IDS.draft, new Blob(["abc"], { type: "video/webm" }));
  await persistRecordingStore(upsertRecordingItem(emptyRecordingStore(), {
    schema_version: 1, kind: "video", source: "extension", draft_id: IDS.draft,
    created_at: BASE_TIME, updated_at: BASE_TIME, project_id: null, task_id: null,
    url: "", page_title: "", viewport: validViewport(), annotations: [], summary: "", upload_state: "local",
    media: { mime: "video/webm", size_bytes: 3, width: 640, height: 480, duration_ms: 1000, ...stats },
  }), h.storage);
}

const legacyStats = { fps: 29.97, frame_count: 30 };

for (const edit of ["none", "statistics", "bytes"]) {
  test(`legacy video after interrupted POST: ${edit === "none" ? "recover exact multipart and key" : `hold changed ${edit}`}`, async () => {
    const edited = edit !== "none";
    let interrupt = true;
    const h = createHarness(({ form }) => form && interrupt ? Promise.reject(new TypeError("offline")) : undefined);
    await seedVideo(h, legacyStats);
    const send = { type: MSG.apiSubmitRecording, recordingId: IDS.draft, projectId: IDS.project };
    assert.equal((await call(h.router, send)).ok, false);
    const [item] = (await loadQueueStore(h.storage)).items;
    // Recorded with the original required-statistics serializer.
    assert.equal(item!.fingerprint, "bff84e1d98a51271a06411903f2ca4d85e0cc76c6d5da062b4d38cca2fdf4f77");
    const store = await loadRecordingStore(h.storage);
    if (edit === "statistics") {
      delete store.recordings[0]!.media.fps;
      delete store.recordings[0]!.media.frame_count;
      await persistRecordingStore(store, h.storage);
    } else if (edit === "bytes") {
      await h.mediaStore.put(IDS.draft, new Blob(["xyz"], { type: "video/webm" }));
    }
    interrupt = false;
    const result = expectOk(await call<{ sent: string[] }>(h.restart(), { type: MSG.apiProcessQueue, retryAll: true }));
    assert.deepEqual(result.sent, edited ? [] : [IDS.draft]);
    const posts = h.calls.fetch.filter(entry => entry.form);
    assert.equal(posts.length, edited ? 1 : 2);
    for (const post of posts) {
      assert.equal(new Headers(post.init.headers).get("Idempotency-Key"), item!.idempotency_key);
      assert.deepEqual(JSON.parse(String(post.form!.get("metadata"))).media,
        { width: 640, height: 480, duration_ms: 1000, fps: 29.97, frame_count: 30 });
      assert.equal(await (post.form!.get("media") as File).text(), "abc");
    }
    assert.equal((await loadReceiptStore(h.storage)).receipts.length, edited ? 0 : 1);
    assert.equal((await loadQueueStore(h.storage)).items[0]?.hold, edited ? "edited" : undefined);
  });
}

test("preflight distinguishes missing statistics from zero limits and enforces legacy statistics", async () => {
  for (const [stats, limits] of [
    [{}, { max_fps: 0 }], [{}, { max_frame_count: 0 }],
    [legacyStats, { max_fps: 29 }], [legacyStats, { max_frame_count: 29 }],
  ] as const) {
    const h = createHarness();
    await seedVideo(h, stats);
    h.setInitResponse(limits);
    const result = await call(h.router, { type: MSG.apiSubmitRecording, recordingId: IDS.draft, projectId: IDS.project });
    assert.equal(!result.ok && result.error.code, "validation_failed");
    assert.equal(h.lastForm, undefined);
  }
});

test("offline video/trace queue retries with stable idempotency key and offline export includes redacted files", async () => {
  const h = createHarness();
  await h.connect();
  const recordingId = await startVideo(h);
  await completeVideo(h, recordingId);
  h.setFetchMode("offline");
  const failed = await call(h.router, {
    type: MSG.apiSubmitRecording,
    recordingId,
    projectId: IDS.project,
  });
  assert.equal(failed.ok, false);
  if (!failed.ok) {
    assert.equal(failed.error.code, "network_error");
    assert.equal(failed.error.status, 0);
  }
  let queue = await loadQueueStore(h.storage);
  assert.equal(queue.items.length, 1);
  assert.equal(queue.items[0]!.status, "retry_wait");
  const idempotencyKey = queue.items[0]!.idempotency_key;
  assert.ok(idempotencyKey);
  const afterFail = await loadRecordingStore(h.storage);
  assert.equal(afterFail.recordings.length, 1);
  assert.equal(afterFail.recordings[0]!.upload_state, "local");
  assert.equal((await h.mediaStore.get(recordingId))?.size, 10);

  const exported = expectOk(
    await call<{ filename: string; json: string; count: number }>(h.router, { type: MSG.draftExportBundle }),
  );
  assert.equal(exported.count, 1);
  const bundle = parseOfflineBundle(exported.json);
  assert.ok(bundle.files["recordings.json"]);
  assert.equal(exported.json.includes(VALID_PAT), false);
  assert.equal(exported.json.includes('"server_url"'), false);
  assert.equal(exported.json.includes('"token"'), false);

  h.setFetchMode("normal");
  const processed = expectOk(
    await call<{ sent: string[]; remaining: number; failed: number }>(h.router, {
      type: MSG.apiProcessQueue,
      retryAll: true,
    }),
  );
  assert.deepEqual(processed.sent, [recordingId]);
  assert.equal(processed.remaining, 0);
  assert.equal(processed.failed, 0);
  const submitCall = h.calls.fetch.find((entry) => entry.url.endsWith(`/projects/${IDS.project}/captures`));
  assert.ok(submitCall);
  const headers = submitCall!.init.headers as Record<string, string>;
  assert.equal(headers["Idempotency-Key"], idempotencyKey);
  queue = await loadQueueStore(h.storage);
  assert.equal(queue.items.length, 0);
  assert.equal((await loadRecordingStore(h.storage)).recordings.length, 0);
  assert.equal((await loadReceiptStore(h.storage)).receipts.length, 1);

  // Offline trace draft export and import into a fresh harness.
  const trace: TraceDraft = {
    schema_version: 1,
    draft_id: newUuidV7(1_700_000_050_000),
    created_at: BASE_TIME,
    updated_at: BASE_TIME,
    kind: "trace",
    source: "extension",
    project_id: null,
    task_id: null,
    url: "https://example.test/checkout",
    page_title: `Trace ${VALID_PAT}`,
    viewport: validViewport(),
    media: { width: 1440, height: 900 },
    annotations: [],
    summary: `trace summary ${OTHER_PAT}`,
    upload_state: "local",
    trace: {
      version: 1,
      console: [{ level: "error", timestamp_ms: 1, message: `error ${VALID_PAT}` }],
      network: [{ method: "GET", url: "https://example.test/a?page=1", status: 200 }],
      actions: [{ kind: "key", timestamp_ms: 2 }],
    },
  };
  await persistRecordingStore(upsertRecordingItem(emptyRecordingStore(), trace), h.storage);
  const exportedTrace = expectOk(
    await call<{ json: string; count: number }>(h.router, { type: MSG.draftExportBundle }),
  );
  assert.equal(exportedTrace.count, 1);
  assert.ok(parseOfflineBundle(exportedTrace.json).files["traces.json"]);
  assert.equal(exportedTrace.json.includes(VALID_PAT), false);
  assert.equal(exportedTrace.json.includes(OTHER_PAT), false);
  const fresh = createHarness();
  const imported = expectOk(
    await call<{ imported_count: number; imported_recordings_count: number }>(fresh.router, {
      type: MSG.draftImportBundle,
      json: exportedTrace.json,
    }),
  );
  assert.equal(imported.imported_count, 0);
  assert.equal(imported.imported_recordings_count, 1);
  const importedStore = await loadRecordingStore(fresh.storage);
  assert.equal(importedStore.traces.length, 1);
  assert.equal(JSON.stringify(importedStore).includes(VALID_PAT), false);
  // Clear all also clears recording/trace drafts.
  const cleared = expectOk(await call<{ store: { drafts: unknown[] } }>(fresh.router, { type: MSG.draftClearAll }));
  assert.equal(cleared.store.drafts.length, 0);
  const clearedRecordings = await loadRecordingStore(fresh.storage);
  assert.equal(clearedRecordings.traces.length, 0);
});

test("upload errors 401/403/413/429 and server caps are typed, redacted and queued correctly", async () => {
  const h = createHarness();
  await h.connect();
  const recordingId = await startVideo(h);
  await completeVideo(h, recordingId);

  // 401 auth failure: non-retryable failed draft, no token echo.
  h.setError({
    status: 401,
    body: { error: { code: "invalid_token", message: `bad token ${VALID_PAT}`, request_id: IDS.user, retryable: false } },
  });
  const unauthorized = await call(h.router, {
    type: MSG.apiSubmitRecording,
    recordingId,
    projectId: IDS.project,
  });
  assert.equal(unauthorized.ok, false);
  if (!unauthorized.ok) {
    assert.equal(unauthorized.error.code, "invalid_token");
    assert.equal(unauthorized.error.status, 401);
    assert.equal(unauthorized.error.message.includes(VALID_PAT), false);
  }
  let queue = await loadQueueStore(h.storage);
  assert.equal(queue.items[0]!.status, "failed");
  let store = await loadRecordingStore(h.storage);
  assert.equal(store.recordings[0]!.upload_state, "failed");
  assert.equal(store.recordings[0]!.last_error?.includes(VALID_PAT), false);

  // 403 insufficient scope: non-retryable.
  h.setError({
    status: 403,
    body: { error: { code: "insufficient_scope", message: "Missing capture:write scope.", retryable: false } },
  });
  const forbidden = await call(h.router, {
    type: MSG.apiSubmitRecording,
    recordingId,
    projectId: IDS.project,
  });
  assert.equal(forbidden.ok, false);
  if (!forbidden.ok) {
    assert.equal(forbidden.error.code, "insufficient_scope");
    assert.equal(forbidden.error.status, 403);
  }

  // 413 from server envelope is non-retryable and preserves max_bytes details.
  h.setError({
    status: 413,
    body: { error: { code: "payload_too_large", message: "too large", retryable: false, details: { max_bytes: 5 } } },
  });
  const tooLarge = await call(h.router, {
    type: MSG.apiSubmitRecording,
    recordingId,
    projectId: IDS.project,
  });
  assert.equal(tooLarge.ok, false);
  if (!tooLarge.ok) {
    assert.equal(tooLarge.error.code, "payload_too_large");
    assert.equal(tooLarge.error.status, 413);
    assert.deepEqual(tooLarge.error.details, { max_bytes: 5 });
  }

  // 429 rate limit is retryable with Retry-After respected.
  h.setError({
    status: 429,
    headers: { "retry-after": "12" },
    body: { error: { code: "rate_limited", message: "slow down", retryable: true, details: { retry_after_ms: 12_000 } } },
  });
  const limited = await call(h.router, {
    type: MSG.apiSubmitRecording,
    recordingId,
    projectId: IDS.project,
  });
  assert.equal(limited.ok, false);
  if (!limited.ok) {
    assert.equal(limited.error.code, "rate_limited");
    assert.equal(limited.error.status, 429);
  }
  queue = await loadQueueStore(h.storage);
  assert.equal(queue.items[0]!.status, "retry_wait");
  assert.equal(queue.items[0]!.next_retry_at, BASE_DATE.getTime() + 500 + 16_000);

  // Server init caps reject before uploading media (413/422/415) and no capture POST occurs.
  h.setError(null);
  h.setFetchMode("normal");
  h.setInitResponse({ max_media_bytes_for_kind: 5 });
  const beforeCaptures = h.calls.fetch.filter((entry) => entry.url.endsWith(`/projects/${IDS.project}/captures`)).length;
  const capFailure = await call(h.router, {
    type: MSG.apiSubmitRecording,
    recordingId,
    projectId: IDS.project,
  });
  assert.equal(capFailure.ok, false);
  if (!capFailure.ok) {
    assert.equal(capFailure.error.code, "payload_too_large");
    assert.equal(capFailure.error.status, 413);
  }
  const afterCaptures = h.calls.fetch.filter((entry) => entry.url.endsWith(`/projects/${IDS.project}/captures`)).length;
  assert.equal(afterCaptures, beforeCaptures);
  h.setInitResponse({
    max_media_bytes_for_kind: 500 * 1024 * 1024,
    max_duration_ms: 1_000,
  });
  const durationFailure = await call(h.router, {
    type: MSG.apiSubmitRecording,
    recordingId,
    projectId: IDS.project,
  });
  assert.equal(durationFailure.ok, false);
  if (!durationFailure.ok) {
    assert.equal(durationFailure.error.code, "validation_failed");
    assert.equal(durationFailure.error.status, 422);
  }
  h.setInitResponse({ max_duration_ms: 3_600_000, allowed_media_mimes: ["video/mp4"] });
  const mimeFailure = await call(h.router, {
    type: MSG.apiSubmitRecording,
    recordingId,
    projectId: IDS.project,
  });
  assert.equal(mimeFailure.ok, false);
  if (!mimeFailure.ok) {
    assert.equal(mimeFailure.error.code, "unsupported_media_type");
    assert.equal(mimeFailure.error.status, 415);
  }
  h.setInitResponse({ allowed_media_mimes: ["video/webm", "video/mp4"] });
  void store;
});

test("offline trace draft queues, exports and retries with the same idempotency key", async () => {
  const h = createHarness();
  await h.connect();
  const started = expectOk(
    await call<{ status: { recording_id: string } }>(h.router, {
      type: MSG.traceStart,
      target,
      userInitiated: true,
    }),
  );
  h.emitDebuggerEvent("Network.requestWillBeSent", {
    requestId: "req",
    request: {
      method: "GET",
      url: `https://example.test/api?token=${TRACE_TOKEN}&page=2`,
      headers: { Cookie: "session=cookie-secret" },
    },
  });
  const stopped = expectOk(
    await call<{ status: { draft_id: string; state: string } }>(h.router, {
      type: MSG.traceStop, recordingId: started.status.recording_id,
    }),
  );
  assert.equal(stopped.status.state, "ready");
  const recordingId = stopped.status.draft_id;
  assert.equal(recordingId, started.status.recording_id);
  h.setFetchMode("offline");
  const failed = await call(h.router, {
    type: MSG.apiSubmitRecording,
    recordingId,
    projectId: IDS.project,
  });
  assert.equal(failed.ok, false);
  if (!failed.ok) assert.equal(failed.error.code, "network_error");
  let queue = await loadQueueStore(h.storage);
  assert.equal(queue.items.length, 1);
  assert.equal(queue.items[0]!.status, "retry_wait");
  const key = queue.items[0]!.idempotency_key;
  const offlineStore = await loadRecordingStore(h.storage);
  assert.equal(offlineStore.traces.length, 1);
  assert.equal(JSON.stringify(offlineStore).includes(TRACE_TOKEN), false);
  assert.equal(JSON.stringify(offlineStore).includes("cookie-secret"), false);
  const exported = expectOk(await call<{ json: string; count: number }>(h.router, { type: MSG.draftExportBundle }));
  assert.equal(exported.count, 1);
  const bundle = parseOfflineBundle(exported.json);
  assert.ok(bundle.files["traces.json"]);
  assert.equal(exported.json.includes(TRACE_TOKEN), false);
  assert.equal(exported.json.includes("cookie-secret"), false);

  h.setFetchMode("normal");
  const processed = expectOk(
    await call<{ sent: string[]; remaining: number; failed: number }>(h.router, {
      type: MSG.apiProcessQueue,
      retryAll: true,
    }),
  );
  assert.deepEqual(processed.sent, [recordingId]);
  assert.equal(processed.remaining, 0);
  const submitCall = h.calls.fetch.find((entry) => entry.url.endsWith(`/projects/${IDS.project}/captures`));
  assert.ok(submitCall);
  const headers = submitCall!.init.headers as Record<string, string>;
  assert.equal(headers["Idempotency-Key"], key);
  assert.deepEqual([...submitCall!.form!.keys()], ["metadata", "trace"]);
  const traceJson = await (submitCall!.form!.get("trace") as File).text();
  assert.equal(traceJson.includes(TRACE_TOKEN), false);
  assert.equal(traceJson.includes("cookie-secret"), false);
  assert.equal(traceJson.includes("page=2"), true);
  queue = await loadQueueStore(h.storage);
  assert.equal(queue.items.length, 0);
  assert.equal((await loadRecordingStore(h.storage)).traces.length, 0);
});

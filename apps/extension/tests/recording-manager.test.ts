import test from "node:test";
import assert from "node:assert/strict";
import { newUuidV7 } from "@atrium/annotations";
import {
  RecordingError,
  RecordingManager,
  type RecordingDebuggerBridge,
  type RecordingDeps,
} from "../src/background/recording.ts";
import { MSG } from "../src/lib/messages.ts";
import { createVideoMarkerAnnotation } from "../src/overlay/timeline.ts";
import {
  MemoryRecordingMediaStore,
  recordingItemToUploadMetadata,
  replaceRecordingAnnotations,
  loadRecordingSession,
  loadRecordingStatus,
  loadRecordingStore,
  persistRecordingSession,
  persistRecordingStatus,
  type RecordingSession,
  type RecordingStatus,
} from "../src/lib/recording-drafts.ts";
import { createMemoryStorage, type StorageAreaLike } from "../src/lib/storage.ts";
import { BASE_DATE, IDS, OTHER_PAT, VALID_PAT, validViewport } from "./helpers.ts";
import { TraceCollector } from "../src/background/recording-trace.ts";

let idCounter = 0;
function nextId(): string {
  idCounter += 1;
  return newUuidV7(BASE_DATE.getTime() + idCounter * 1000);
}

function b64(text: string): string {
  return Buffer.from(text, "utf8").toString("base64");
}

interface HarnessOptions {
  permissionGranted?: boolean;
  debuggerAttachFails?: boolean;
  config?: RecordingDeps["config"];
  offscreenHasDocument?: boolean;
}

function createHarness(options: HarnessOptions = {}) {
  const storage = createMemoryStorage();
  const sessionStorage = createMemoryStorage();
  const mediaStore = new MemoryRecordingMediaStore();
  let now = BASE_DATE.getTime();
  const calls = {
    permissionsContains: [] as Array<{ permissions?: string[] }>,
    permissionsRequest: [] as Array<{ permissions?: string[] }>,
    permissionsRemove: [] as Array<{ permissions?: string[] }>,
    offscreenEnsure: 0,
    offscreenClose: 0,
    offscreenSends: [] as unknown[],
    streamIds: [] as number[],
    debuggerAttach: [] as Array<{ tabId: number }>,
    debuggerDetach: [] as Array<{ tabId: number }>,
    debuggerCommands: [] as Array<{ tabId: number; method: string }>,
    injectActionTrace: [] as number[],
    stopActionTrace: [] as number[],
  };
  let detachListeners: Array<(source: { tabId?: number }, reason: string) => void> = [];
  let eventListeners: Array<(source: { tabId?: number }, method: string, params?: unknown) => void> = [];
  const permissionGrantedRef = { value: options.permissionGranted ?? true };
  let offscreenHasDocument = options.offscreenHasDocument ?? true;
  const debuggerBridge: RecordingDebuggerBridge = {
    async attach(target) {
      if (options.debuggerAttachFails) throw new Error("Cannot attach debugger");
      calls.debuggerAttach.push(target);
    },
    async detach(target) {
      calls.debuggerDetach.push(target);
    },
    async sendCommand(target, method) {
      calls.debuggerCommands.push({ tabId: target.tabId, method });
      return {};
    },
    onEvent(listener) {
      eventListeners = [listener];
    },
    onDetach(listener) {
      detachListeners = [listener];
    },
  };
  const deps: RecordingDeps = {
    storage,
    sessionStorage,
    mediaStore,
    permissions: {
      async contains(query) {
        calls.permissionsContains.push(query);
        return permissionGrantedRef.value;
      },
      async request(query) {
        calls.permissionsRequest.push(query);
        return permissionGrantedRef.value;
      },
      async remove(query) {
        calls.permissionsRemove.push(query);
        return true;
      },
    },
    offscreen: {
      async ensureDocument() {
        calls.offscreenEnsure += 1;
      },
      async closeDocument() {
        calls.offscreenClose += 1;
      },
      async hasDocument() {
        return offscreenHasDocument;
      },
      async send(message) {
        calls.offscreenSends.push(message);
        return { ok: true, captureStopped: (message as { type: string }).type === MSG.offscreenRecordingStop };
      },
    },
    tabCapture: {
      async getMediaStreamId(tabId) {
        calls.streamIds.push(tabId);
        return "stream-id-1";
      },
    },
    debugger: debuggerBridge,
    async injectActionTrace(tabId) {
      calls.injectActionTrace.push(tabId);
    },
    async stopActionTrace(tabId) {
      calls.stopActionTrace.push(tabId);
    },
    now: () => now,
    newId: () => nextId(),
    config: options.config,
  };
  const manager = new RecordingManager(deps);
  const tab = {
    id: 7,
    windowId: 3,
    url: "https://example.test/checkout",
    title: "Checkout",
  };
  return {
    manager,
    deps,
    storage,
    sessionStorage,
    mediaStore,
    calls,
    tab,
    setNow(value: number) {
      now = value;
    },
    setOffscreenHasDocument(value: boolean) {
      offscreenHasDocument = value;
    },
    setPermissionGranted(value: boolean) {
      permissionGrantedRef.value = value;
    },
    emitDebuggerEvent(tabId: number, method: string, params?: unknown) {
      for (const listener of eventListeners) listener({ tabId }, method, params);
    },
    emitDebuggerDetach(tabId: number, reason: string) {
      for (const listener of detachListeners) listener({ tabId }, reason);
    },
    async startVideo(options: { attachTrace?: boolean } = {}): Promise<RecordingStatus> {
      return manager.startRecording({
        tab,
        viewport: validViewport(),
        userInitiated: true,
        attachTrace: options.attachTrace === true,
      });
    },
    async completeVideo(recordingId: string, overrides: Record<string, unknown> = {}): Promise<RecordingStatus> {
      await manager.handleOffscreenMessage({
        type: MSG.recordingStateEvent, recordingId, state: "stopping", captureStopped: true,
      });
      const session = await manager.activeSession();
      return manager.handleOffscreenMessage({
        type: MSG.recordingCompleteEvent,
        recordingId,
        mime: "video/webm",
        width: 1280,
        height: 720,
        duration_ms: 2_000,
        playback_ms: 2_000,
        media_revision: await mediaStore.revision(recordingId),
        chunks: session?.chunks,
        size_bytes: session?.bytes_received,
        stop_reason: "user",
        truncated: false,
        warnings: [],
        ...overrides,
      });
    },
  };
}

type Harness = ReturnType<typeof createHarness>;

async function startAndSendChunk(h: Harness, text = "video-bytes"): Promise<RecordingStatus> {
  const status = await h.startVideo();
  assert.equal(status.state, "recording");
  assert.ok(status.recording_id);
  h.setNow(BASE_DATE.getTime() + 500);
  await h.manager.handleOffscreenMessage({
    type: MSG.recordingChunk,
    recordingId: status.recording_id,
    seq: 1,
    mime: "video/webm",
    data_base64: b64(text),
  });
  return status;
}

test("recording start requires explicit user click and granted optional permissions", async () => {
  const h = createHarness({ permissionGranted: false });
  await assert.rejects(
    () => h.manager.startRecording({ tab: h.tab, userInitiated: false }),
    (error: unknown) => error instanceof RecordingError && error.code === "consent_required" && error.status === 422,
  );
  assert.equal(h.calls.offscreenEnsure, 0);
  await assert.rejects(
    () => h.startVideo(),
    (error: unknown) => error instanceof RecordingError && error.code === "permission_denied" && error.status === 403,
  );
  assert.deepEqual(h.calls.permissionsRequest[0], { permissions: ["offscreen"] });
  assert.equal(h.calls.offscreenEnsure, 0);
  assert.equal(h.calls.streamIds.length, 0);

  h.setPermissionGranted(true);
  const status = await h.startVideo();
  assert.equal(status.state, "recording");
  assert.equal(status.kind, "video");
  assert.equal(status.debugger_active, false);
  assert.equal(h.calls.offscreenEnsure, 1);
  assert.deepEqual(h.calls.streamIds, [7]);
  const startMessage = h.calls.offscreenSends[0] as Record<string, unknown>;
  assert.equal(startMessage.type, MSG.offscreenRecordingStart);
  assert.equal(startMessage.tabId, 7);
  assert.equal(startMessage.streamId, "stream-id-1");
  assert.ok(typeof startMessage.recordingId === "string");
  const session = await loadRecordingSession(h.sessionStorage);
  assert.equal(session?.kind, "video");
  assert.equal(session?.tab_id, 7);
  const storedStatus = await loadRecordingStatus(h.storage);
  assert.equal(storedStatus.state, "recording");
  // Recursing while active is rejected, not silently restarted.
  await assert.rejects(
    () => h.startVideo(),
    (error: unknown) => error instanceof RecordingError && error.code === "already_recording" && error.status === 409,
  );
});

test("video recording stores bounded chunks, finalizes a redacted ready draft and cleans up", async () => {
  const h = createHarness();
  const status = await startAndSendChunk(h, "0123456789");
  assert.equal(status.recording_id !== null, true);
  assert.equal(h.mediaStore.size(status.recording_id!), 10);
  assert.equal((await h.manager.getStatus()).state, "recording");
  h.setNow(BASE_DATE.getTime() + 2_000);
  const processing = await h.manager.stopRecording();
  assert.equal(processing.state, "processing");
  assert.equal(
    h.calls.offscreenSends.some(
      (msg) => (msg as { type?: string }).type === MSG.offscreenRecordingStop,
    ),
    true,
  );
  const ready = await h.completeVideo(status.recording_id!);
  assert.equal(ready.state, "ready");
  assert.equal(ready.kind, "video");
  assert.equal(ready.draft_id, status.recording_id);
  assert.equal(ready.debugger_active, false);
  const store = await loadRecordingStore(h.storage);
  assert.equal(store.recordings.length, 1);
  const draft = store.recordings[0]!;
  assert.equal(draft.draft_id, status.recording_id);
  assert.equal(draft.kind, "video");
  assert.equal(draft.project_id, null);
  assert.equal(draft.task_id, null);
  assert.deepEqual(draft.media, {
    mime: "video/webm",
    size_bytes: 10,
    width: 1280,
    height: 720,
    duration_ms: 2_000,
  });
  assert.equal(draft.upload_state, "local");
  assert.equal((await h.mediaStore.get(draft.draft_id))?.size, 10);
  assert.equal(await loadRecordingSession(h.sessionStorage), null);
  assert.equal(h.calls.offscreenClose >= 1, true);
  assert.deepEqual(h.calls.permissionsRemove, [{ permissions: ["offscreen"] }]);
  assert.equal(h.calls.debuggerAttach.length, 0);
});

test("keep elapsed time through Stop but constrain notes and uploads to the measured video", async () => {
  const h = createHarness();
  const id = (await startAndSendChunk(h)).recording_id!;
  const status = await h.completeVideo(id, {
    duration_ms: 119_900, playback_ms: 118_355, stop_reason: "duration_cap",
    frame_gap: { start_ms: 21_203, end_ms: 27_432 },
  });
  const saved = await loadRecordingStatus(h.storage);
  assert.equal(status.state, "ready");
  assert.equal(saved.elapsed_ms, 119_900);
  assert.ok(saved.warnings.includes("recording_timeline_difference:118355"));
  const [draft] = (await loadRecordingStore(h.storage)).recordings;
  assert.ok(draft);
  assert.equal(draft.media.duration_ms, 118_355);
  assert.equal(draft.capture_elapsed_ms, 119_900);
  assert.equal(draft.timeline_estimated, undefined);
  assert.deepEqual(draft.frame_gap, { start_ms: 21_203, end_ms: 27_432 });
  assert.equal("frame_gap" in recordingItemToUploadMetadata(draft), false);
  assert.equal("frame_gap" in recordingItemToUploadMetadata(draft).media, false);
  assert.equal(recordingItemToUploadMetadata(draft).media.duration_ms, 118_355);
  assert.equal("capture_elapsed_ms" in recordingItemToUploadMetadata(draft), false);
  const marker = createVideoMarkerAnnotation(draft, 118_355, 118_355, { color: "#f43f5e" });
  assert.equal(replaceRecordingAnnotations(draft, [marker]).annotations.length, 1);
  assert.throws(() => replaceRecordingAnnotations(draft, [{ ...marker, time: { at_ms: 118_356 } }]));
  assert.equal((await new RecordingManager(h.deps).recover()).elapsed_ms, 119_900);
});

test("short frame intervals, unknown duration and elapsed time over the cap are distinguished", async () => {
  for (const [playback, duration, warning] of [
    [1_938, 1_938, false], [1_001, 1_001, false], [1_000, 1_000, true], [null, 2_000, true],
  ] as const) {
    const h = createHarness();
    const id = (await startAndSendChunk(h)).recording_id!;
    const saved = await h.completeVideo(id, { playback_ms: playback });
    assert.equal(saved.elapsed_ms, 2_000);
    const [draft] = (await loadRecordingStore(h.storage)).recordings;
    assert.equal(draft?.media.duration_ms, duration);
    assert.equal(draft?.timeline_estimated, playback === null ? true : undefined);
    assert.equal(draft?.capture_elapsed_ms, 2_000);
    assert.equal(saved.warnings.some(w => w.startsWith("recording_timeline_")), warning);
    if (playback === null) assert.ok(saved.warnings.includes("recording_timeline_estimated"));
  }
  const h = createHarness();
  const id = (await startAndSendChunk(h)).recording_id!;
  const result = await h.completeVideo(id, { duration_ms: 120_001, playback_ms: 118_355 });
  assert.equal(result.error?.code, "recording_invalid_metadata");
  assert.equal(h.mediaStore.size(id), 0);
});

for (const [field, value] of [
  ["width", 1921], ["height", 1081], ["width", 640.25], ["height", 479.8],
  ["duration_ms", 120001], ["duration_ms", 1.25], ["duration_ms", 0.6],
  ["playback_ms", 120001], ["playback_ms", 1.25], ["playback_ms", 0], ["playback_ms", "1000"],
  ["playback_ms", undefined], ["playback_ms", -1],
  ["frame_gap", { start_ms: 0, end_ms: 2_001 }], ["frame_gap", { start_ms: 0, end_ms: 999 }],
  ["frame_gap", { start_ms: -1, end_ms: 2000 }], ["frame_gap", { start_ms: 0, end_ms: 1_500, data: "extra" }],
  ["frame_gap", null],
  ["stop_reason", "size_cap"], ["truncated", true], ["media_revision", null],
  ["media_revision", IDS.draft], ["size_bytes", undefined], ["chunks", undefined],
  ["fps", 30], ["frame_count", 60],
] as const) test(`finalization rejects ${field}=${value} and removes only the incomplete recording`, async () => {
  const h = createHarness();
  const id = (await startAndSendChunk(h)).recording_id!;
  const result = await h.completeVideo(id, { [field]: value });
  assert.equal(result.error?.code, "recording_invalid_metadata");
  assert.equal(await h.manager.activeSession(), null);
  assert.equal((await loadRecordingStore(h.storage)).recordings.length, 0);
  assert.equal(h.mediaStore.size(id), 0);
  assert.ok(h.calls.offscreenClose && h.calls.permissionsRemove.length);
});

test("the configured resolution and duration also apply to the offscreen receipt", async () => {
  for (const [width, height, duration_ms] of [[641, 480, 400], [640, 481, 400], [640, 480, 401]]) {
    const h = createHarness({ config: { maxWidth: 640, maxHeight: 480, maxDurationMs: 400 } });
    const id = (await startAndSendChunk(h)).recording_id!;
    const result = await h.completeVideo(id, { width, height, duration_ms, playback_ms: 390 });
    assert.equal(result.error?.code, "recording_invalid_metadata");
    assert.equal(h.mediaStore.size(id), 0);
  }
});

test("the frame budget limits both the capture clock and the video endpoint", async () => {
  for (const [duration_ms, playback_ms] of [[1000, 1001], [1001, 1000], [1000, 1000]] as const) {
    const h = createHarness({ config: { maxFrameCount: 30, fps: 30 } });
    const id = (await startAndSendChunk(h)).recording_id!;
    const result = await h.completeVideo(id, { duration_ms, playback_ms });
    if (duration_ms === 1000 && playback_ms === 1000) assert.equal(result.state, "ready");
    else {
      assert.equal(result.error?.code, "recording_invalid_metadata");
      assert.equal(h.mediaStore.size(id), 0);
    }
  }
});

test("the old nominal frame rate and inferred frame count cannot be persisted as measurements", async () => {
  const h = createHarness();
  const id = (await startAndSendChunk(h)).recording_id!;
  const result = await h.completeVideo(id, { fps: 30, frame_count: 60 });
  assert.equal(result.error?.code, "recording_invalid_metadata");
  assert.equal((await loadRecordingStore(h.storage)).recordings.length, 0);
  assert.equal(h.mediaStore.size(id), 0);
});

test("a failed session write after appending the last chunk cleans up that exact revision", async () => {
  const h = createHarness();
  const id = (await startAndSendChunk(h)).recording_id!;
  const save = h.sessionStorage.set.bind(h.sessionStorage);
  h.sessionStorage.set = async values => {
    if (values["atrium.recording.session.v1"]) throw new Error("session write failed");
    await save(values);
  };
  const result = await h.manager.handleOffscreenMessage({
    type: MSG.recordingChunk, recordingId: id, seq: 2, mime: "video/webm", data_base64: b64("b"),
  });
  assert.equal(result.error?.code, "recording_chunk_failed");
  assert.equal(h.mediaStore.size(id), 0);
  assert.equal(await h.manager.activeSession(), null);
});

for (const step of ["next chunk", "complete", "cancel", "during read", "after restart"]) {
  test(`another media revision is never overwritten, saved or deleted on ${step}`, async () => {
    const h = createHarness();
    const id = (await startAndSendChunk(h, "12345")).recording_id!;
    const expected = await h.mediaStore.revision(id);
    const replace = () => h.mediaStore.put(id, new Blob(["other"], { type: "video/webm" }));
    const get = h.mediaStore.get.bind(h.mediaStore);
    if (step === "during read") {
      h.mediaStore.get = async key => {
        const blob = await get(key);
        await replace();
        return blob;
      };
    } else await replace();
    if (step === "next chunk") {
      const status = await h.manager.handleOffscreenMessage({
        type: MSG.recordingChunk, recordingId: id, seq: 2, mime: "video/webm", data_base64: b64("a"),
      });
      assert.equal(status.state, "error");
    } else if (step === "cancel") {
      assert.equal((await h.manager.cancelRecording()).state, "idle");
    } else if (step === "after restart") {
      h.setOffscreenHasDocument(false);
      assert.equal((await new RecordingManager(h.deps).recover()).state, "error");
    } else {
      const status = await h.completeVideo(id, { media_revision: expected });
      assert.equal(status.state, "error");
    }
    assert.equal(await (await get(id))?.text(), "other");
    assert.notEqual(await h.mediaStore.revision(id), expected);
    assert.equal((await loadRecordingStore(h.storage)).recordings.length, 0);
    assert.equal(await h.manager.activeSession(), null);
  });
}

test("automatic stop ends trace collection before local media inspection", async () => {
  const h = createHarness();
  const id = (await h.startVideo({ attachTrace: true })).recording_id!;
  h.emitDebuggerEvent(7, "Runtime.consoleAPICalled", { type: "log", args: [{ value: "before" }] });
  const stopped = { type: MSG.recordingStateEvent, recordingId: id, state: "stopping", captureStopped: true };
  const status = await h.manager.handleOffscreenMessage(stopped);
  assert.equal(status.state, "processing");
  assert.equal(status.debugger_active, false);
  await h.manager.handleOffscreenMessage(stopped);
  await h.manager.stopRecording();
  assert.deepEqual(h.calls.debuggerDetach, [{ tabId: 7 }]);
  assert.deepEqual(h.calls.stopActionTrace, [7]);
  assert.equal(h.calls.offscreenSends.length, 1);
  h.emitDebuggerEvent(7, "Runtime.consoleAPICalled", { type: "log", args: [{ value: "after" }] });
  await h.manager.handleOffscreenMessage({
    type: MSG.recordingChunk, recordingId: id, seq: 1, mime: "video/webm", data_base64: b64("last"),
  });
  assert.equal((await h.completeVideo(id, { stop_reason: "duration_cap" })).state, "ready");
  const draft = (await loadRecordingStore(h.storage)).recordings[0]!;
  assert.equal(draft.trace!.console.length, 1);
  assert.match(JSON.stringify(draft.trace), /before/);
  assert.doesNotMatch(JSON.stringify(draft.trace), /after/);
});

test("invalid/empty recorder metadata and chunk size cap abort with typed error cleanup", async () => {
  const h = createHarness({ config: { maxSizeBytes: 8 } });
  const status = await h.startVideo();
  const errorStatus = await h.manager.handleOffscreenMessage({
    type: MSG.recordingChunk,
    recordingId: status.recording_id,
    seq: 1,
    mime: "video/webm",
    data_base64: b64("123456789"),
  });
  assert.equal(errorStatus.state, "error");
  assert.equal(errorStatus.error?.code, "recording_too_large");
  assert.equal(await loadRecordingSession(h.sessionStorage), null);
  assert.equal(h.calls.offscreenClose >= 1, true);
  assert.equal(h.calls.permissionsRemove.length >= 1, true);
  assert.equal((await loadRecordingStore(h.storage)).recordings.length, 0);
  // no session -> offscreen events rejected
  await assert.rejects(
    () => h.manager.handleOffscreenMessage({ type: MSG.recordingChunk, recordingId: "x", data_base64: b64("a") }),
    (error: unknown) => error instanceof RecordingError && error.code === "not_recording",
  );

  const h2 = createHarness();
  const status2 = await h2.startVideo();
  const invalid = await h2.completeVideo(status2.recording_id!, { width: 0 });
  assert.equal(invalid.state, "error");
  assert.equal(invalid.error?.code, "recording_invalid_metadata");
  assert.equal((await loadRecordingStore(h2.storage)).recordings.length, 0);

  const h3 = createHarness();
  const status3 = await h3.startVideo();
  const empty = await h3.completeVideo(status3.recording_id!);
  assert.equal(empty.state, "error");
  assert.equal(empty.error?.code, "recording_empty");
});

test("recording can attach a scrubbed debugger/action trace; stop detaches debugger and attaches trace to video", async () => {
  const h = createHarness();
  const status = await h.startVideo({ attachTrace: true });
  assert.equal(status.debugger_active, true);
  assert.deepEqual(h.calls.debuggerAttach, [{ tabId: 7 }]);
  assert.deepEqual(
    h.calls.debuggerCommands.map((command) => command.method),
    ["Network.enable", "Runtime.enable", "Log.enable", "Page.enable"],
  );
  assert.deepEqual(h.calls.injectActionTrace, [7]);
  h.emitDebuggerEvent(7, "Network.requestWillBeSent", {
    requestId: "req1",
    request: {
      method: "GET",
      url: `https://example.test/api?token=${VALID_PAT}&page=1`,
      headers: { Authorization: `Bearer ${OTHER_PAT}`, Cookie: "session=cookie-secret" },
    },
  });
  h.emitDebuggerEvent(7, "Network.responseReceived", {
    requestId: "req1",
    response: { status: 200, headers: { "Set-Cookie": "session=cookie-secret" } },
  });
  h.emitDebuggerEvent(7, "Runtime.consoleAPICalled", {
    type: "log",
    args: [{ type: "string", value: `token ${VALID_PAT} JWT eyJhbGciOiJIUzI1NiJ9.eyJwd2QiOiJ4In0.c2ln` }],
  });
  await h.manager.handleOffscreenMessage({
    type: MSG.recordingChunk,
    recordingId: status.recording_id,
    seq: 1,
    mime: "video/webm",
    data_base64: b64("video-bytes"),
  });
  await h.manager.handleOffscreenMessage({
    type: MSG.recordingChunk,
    recordingId: status.recording_id,
    seq: 2,
    mime: "video/webm",
    data_base64: b64("more"),
  });
  h.manager.handleActionMessage(
    { type: MSG.traceAction, kind: "click", target: `button#pay ${VALID_PAT}` },
    7,
  );
  h.manager.handleActionMessage({ type: MSG.traceAction, kind: "key", target: "input#card" }, 7);
  // Actions from another tab are ignored.
  h.manager.handleActionMessage({ type: MSG.traceAction, kind: "click", target: "button#other" }, 99);
  const processing = await h.manager.stopRecording();
  assert.equal(processing.state, "processing");
  assert.equal(processing.debugger_active, false);
  assert.deepEqual(h.calls.debuggerDetach, [{ tabId: 7 }]);
  assert.deepEqual(h.calls.stopActionTrace, [7]);
  const ready = await h.completeVideo(status.recording_id!, { duration_ms: 1_500 });
  assert.equal(ready.state, "ready");
  const store = await loadRecordingStore(h.storage);
  const draft = store.recordings[0]!;
  assert.ok(draft.trace);
  const traceJson = JSON.stringify(draft.trace);
  for (const secret of [VALID_PAT, OTHER_PAT, "cookie-secret", "eyJhbGci"]) {
    assert.equal(traceJson.includes(secret), false, `video trace leaked ${secret}`);
  }
  assert.equal(draft.trace!.network[0]!.url.includes("page=1"), true);
  assert.equal(draft.trace!.network[0]!.url.includes("token"), false);
  assert.equal(draft.trace!.network[0]!.status, 200);
  assert.equal(draft.trace!.actions.some((action) => action.kind === "key" && action.target !== undefined), false);
  assert.equal(draft.trace!.actions.some((action) => action.target?.includes("button#other")), false);
});

test("trace-only capture starts on explicit click, scrubs secrets before persistence and detaches debugger on stop", async () => {
  const h = createHarness();
  await assert.rejects(
    () => h.manager.startTrace({ tab: h.tab, userInitiated: false }),
    (error: unknown) => error instanceof RecordingError && error.code === "consent_required",
  );
  h.tab.url = `https://example.test/checkout?token=${VALID_PAT}`;
  const status = await h.manager.startTrace({ tab: h.tab, userInitiated: true, viewport: validViewport() });
  assert.equal(status.state, "recording");
  assert.equal(status.kind, "trace");
  assert.equal(status.debugger_active, true);
  assert.equal(h.calls.offscreenEnsure, 0);
  assert.deepEqual(h.calls.debuggerAttach, [{ tabId: 7 }]);
  h.emitDebuggerEvent(7, "Network.requestWillBeSent", {
    requestId: "r1",
    request: {
      method: "POST",
      url: `https://example.test/pay?access_token=${VALID_PAT}&x=1#frag`,
      headers: { Cookie: "sid=cookie-secret" },
      postData: `password=hunter2`,
    },
  });
  h.emitDebuggerEvent(7, "Runtime.consoleAPICalled", {
    type: "warning",
    args: [{ type: "string", value: `JWT eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2ln and ${OTHER_PAT}` }],
  });
  h.manager.handleActionMessage({ type: MSG.traceAction, kind: "key", target: "input#secret" }, 7);
  h.manager.handleActionMessage({ type: MSG.traceAction, kind: "navigation", target: "https://example.test/next?token=abc" }, 7);
  const ready = await h.manager.stopTrace();
  assert.equal(ready.state, "ready");
  assert.equal(ready.kind, "trace");
  assert.equal(ready.debugger_active, false);
  assert.ok(ready.draft_id);
  assert.deepEqual(h.calls.debuggerDetach, [{ tabId: 7 }]);
  assert.deepEqual(h.calls.stopActionTrace, [7]);
  const store = await loadRecordingStore(h.storage);
  assert.equal(store.traces.length, 1);
  const draft = store.traces[0]!;
  assert.equal(draft.kind, "trace");
  assert.equal(draft.media.width, 1440);
  assert.equal(draft.media.height, 900);
  const serialized = JSON.stringify(draft);
  for (const secret of [VALID_PAT, OTHER_PAT, "cookie-secret", "hunter2", "eyJhbGci", "input#secret"]) {
    assert.equal(serialized.includes(secret), false, `trace draft leaked ${secret}`);
  }
  assert.equal(draft.url.includes(VALID_PAT), false);
  assert.equal(draft.trace.network.length, 1);
  assert.equal(draft.trace.actions.some((action) => action.kind === "key" && action.target !== undefined), false);
  assert.equal(await loadRecordingSession(h.sessionStorage), null);
  const statusAfter = await h.manager.getStatus();
  assert.equal(statusAfter.state, "ready");
  assert.equal(statusAfter.trace_entries.network, 1);
});

test("debugger attach failure is typed and cleans up recording permissions/offscreen", async () => {
  const h = createHarness({ debuggerAttachFails: true });
  await assert.rejects(
    () => h.startVideo({ attachTrace: true }),
    (error: unknown) => error instanceof RecordingError && error.code === "debugger_unavailable" && error.status === 422,
  );
  assert.equal(h.calls.offscreenClose >= 1, true);
  assert.equal(h.calls.permissionsRemove.length >= 1, true);
  assert.equal(await loadRecordingSession(h.sessionStorage), null);
  const h2 = createHarness({ debuggerAttachFails: true });
  await assert.rejects(
    () => h2.manager.startTrace({ tab: h2.tab, userInitiated: true }),
    (error: unknown) => error instanceof RecordingError && error.code === "debugger_unavailable",
  );
  assert.equal(await loadRecordingSession(h2.sessionStorage), null);
  assert.deepEqual(h2.calls.stopActionTrace, [7]);
});

test("unexpected debugger detach finalizes partial trace or keeps video with warning; cancel/tab close/nav/panel cleanup", async () => {
  const h = createHarness();
  await h.startVideo({ attachTrace: true });
  h.emitDebuggerEvent(7, "Runtime.consoleAPICalled", { type: "log", args: [{ value: "hello" }] });
  await h.manager.handleTabClosed(7);
  assert.equal((await h.manager.getStatus()).state, "idle");
  assert.equal(await loadRecordingSession(h.sessionStorage), null);
  assert.equal(h.calls.offscreenClose >= 1, true);
  assert.ok(h.calls.debuggerDetach.length >= 1);
  assert.ok(h.calls.stopActionTrace.length >= 1);

  // Navigation/panel close also cancel active sessions.
  const status = await h.startVideo();
  await h.manager.handleTabNavigation(7, "https://example.test/other");
  assert.equal((await h.manager.getStatus()).state, "idle");
  assert.equal(await loadRecordingSession(h.sessionStorage), null);
  await h.startVideo();
  await h.manager.handlePanelClosed();
  assert.equal((await h.manager.getStatus()).state, "idle");
  assert.equal(await loadRecordingSession(h.sessionStorage), null);
  assert.equal((await loadRecordingStore(h.storage)).recordings.length, 0);
  void status;

  // Unexpected detach during trace capture finalizes the partial trace with a warning.
  const h2 = createHarness();
  const traceStatus = await h2.manager.startTrace({ tab: h2.tab, userInitiated: true, viewport: validViewport() });
  h2.emitDebuggerEvent(7, "Runtime.consoleAPICalled", { type: "log", args: [{ value: "partial" }] });
  h2.emitDebuggerDetach(7, "target_closed");
  await new Promise((resolve) => setTimeout(resolve, 0));
  const afterDetach = await h2.manager.getStatus();
  assert.equal(afterDetach.state, "ready");
  assert.equal(afterDetach.kind, "trace");
  assert.equal(afterDetach.debugger_active, false);
  assert.equal(afterDetach.warnings.some((w) => w.includes("debugger_detached")), true);
  const store = await loadRecordingStore(h2.storage);
  assert.equal(store.traces.length, 1);
  assert.equal(store.traces[0]!.draft_id, traceStatus.recording_id);

  // Unexpected detach during video keeps recording but drops debugger_active and stores partial trace.
  const h3 = createHarness();
  const videoStatus = await h3.startVideo({ attachTrace: true });
  h3.emitDebuggerEvent(7, "Runtime.consoleAPICalled", { type: "log", args: [{ value: "partial video trace" }] });
  h3.emitDebuggerDetach(7, "target_closed");
  await new Promise((resolve) => setTimeout(resolve, 0));
  const videoAfter = await h3.manager.getStatus();
  assert.equal(videoAfter.state, "recording");
  assert.equal(videoAfter.debugger_active, false);
  assert.equal(videoAfter.warnings.some((w) => w.includes("debugger_detached")), true);
  await h3.manager.handleOffscreenMessage({
    type: MSG.recordingChunk,
    recordingId: videoStatus.recording_id,
    data_base64: b64("bytes"),
  });
  await h3.completeVideo(videoStatus.recording_id!, { duration_ms: 500 });
  const drafts = await loadRecordingStore(h3.storage);
  const finalVideo = drafts.recordings.find((entry) => entry.draft_id === videoStatus.recording_id);
  assert.ok(finalVideo?.trace);
  assert.equal(finalVideo!.trace!.console.length, 1);
});

test("offscreen error/status messages redact secrets, update warnings and surface typed errors", async () => {
  const h = createHarness();
  const status = await h.startVideo();
  const warnStatus = await h.manager.handleOffscreenMessage({
    type: MSG.recordingWarningEvent,
    recordingId: status.recording_id,
    code: "duration_warning",
    detail: `approaching cap ${VALID_PAT}`,
  });
  assert.equal(warnStatus.state, "recording");
  assert.equal(warnStatus.warnings.length, 1);
  assert.equal(warnStatus.warnings[0]!.includes(VALID_PAT), false);
  const errStatus = await h.manager.handleOffscreenMessage({
    type: MSG.recordingErrorEvent,
    recordingId: status.recording_id,
    code: "recording_failed",
    message: `failed token=${VALID_PAT}`,
  });
  assert.equal(errStatus.state, "error");
  assert.equal(errStatus.error?.code, "recording_failed");
  assert.equal(errStatus.error?.message.includes(VALID_PAT), false);
  assert.equal((await loadRecordingStore(h.storage)).recordings.length, 0);
  assert.equal(await loadRecordingSession(h.sessionStorage), null);
});

test("MV3 recovery restores active session when offscreen exists and aborts interrupted sessions", async () => {
  const h = createHarness({ offscreenHasDocument: true });
  const status = await h.startVideo();
  assert.ok(status.recording_id);
  // Simulate service worker restart: new manager over same storage/session/media stores.
  const restarted = new RecordingManager(h.deps);
  const savedBlob = (await h.mediaStore.get(status.recording_id!)) ?? new Blob([], { type: "video/webm" });
  await restarted.mediaStore.put(status.recording_id!, savedBlob);
  const recovered = await restarted.recover();
  assert.equal(recovered.state, "recording");
  assert.equal(recovered.recording_id, status.recording_id);
  assert.equal(recovered.warnings.includes("service_worker_recovered"), true);
  assert.equal(recovered.debugger_active, false);

  // Without an offscreen document, the session is aborted as interrupted.
  const h2 = createHarness({ offscreenHasDocument: false });
  await h2.startVideo();
  const restarted2 = new RecordingManager({ ...h2.deps, offscreen: { ...h2.deps.offscreen!, hasDocument: async () => false } });
  const interrupted = await restarted2.recover();
  assert.equal(interrupted.state, "error");
  assert.equal(interrupted.error?.code, "recording_interrupted");
  assert.equal(await loadRecordingSession(h2.sessionStorage), null);

  // Stale "recording" status without a session becomes an explicit error, not a fake recording.
  const h3 = createHarness();
  const stale: RecordingStatus = {
    schema_version: 1,
    state: "recording",
    kind: "video",
    recording_id: IDS.draft,
    tab_id: 7,
    started_at: BASE_DATE.getTime(),
    elapsed_ms: 100,
    warnings: [],
    error: null,
    draft_id: null,
    debugger_active: false,
    max_duration_ms: 1_000,
    trace_entries: { console: 0, network: 0, actions: 0 },
  };
  await persistRecordingStatus(stale, h3.storage);
  await persistRecordingSession(null, h3.sessionStorage);
  const restarted3 = new RecordingManager(h3.deps);
  const staleRecovered = await restarted3.recover();
  assert.equal(staleRecovered.state, "error");
  assert.equal(staleRecovered.error?.code, "recording_interrupted");

  // Trace session recovery aborts cleanly too.
  const h4 = createHarness();
  await h4.manager.startTrace({ tab: h4.tab, userInitiated: true, viewport: validViewport() });
  const restarted4 = new RecordingManager(h4.deps);
  const traceRecovered = await restarted4.recover();
  assert.equal(traceRecovered.state, "error");
  assert.equal(traceRecovered.error?.code, "recording_interrupted");
  assert.equal(await loadRecordingSession(h4.sessionStorage), null);
});

test("trace collector direct use and session storage validation reject corrupt data", async () => {
  const collector = new TraceCollector({ nowMs: () => 100 });
  collector.addConsole("info", "ok");
  collector.addNetwork({ method: "GET", url: "https://example.test/a?token=secret&x=1", status: 200 });
  collector.addAction("click", "button#go");
  assert.equal(collector.snapshot().summary.redacted, true);
  const storage: StorageAreaLike = createMemoryStorage({
    "atrium.recording.session.v1": { schema_version: 1, recording_id: "bad" },
  });
  assert.equal(await loadRecordingSession(storage), null);
  const session: RecordingSession = {
    schema_version: 1,
    recording_id: IDS.draft,
    kind: "video",
    tab_id: 1,
    window_id: 2,
    started_at: 1,
    attach_trace: false,
    url: "https://example.test",
    page_title: "x",
    viewport: validViewport(),
    media_key: null,
    bytes_received: 0,
    chunks: 0,
  };
  await persistRecordingSession(session, storage);
  assert.equal((await loadRecordingSession(storage))?.recording_id, IDS.draft);
});

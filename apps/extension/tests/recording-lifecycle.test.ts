import test from "node:test";
import assert from "node:assert/strict";
import { setImmediate } from "node:timers/promises";
import { RecordingManager, type RecordingDeps } from "../src/background/recording.ts";
import { createOffscreenHandler, type OffscreenRuntime } from "../src/offscreen/offscreen.ts";
import type { MediaRecorderLike } from "../src/offscreen/recorder-core.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { MSG } from "../src/lib/messages.ts";
import { recordingStatusModel } from "../src/sidepanel/record-model.ts";
import {
  MAX_RECORDING_DRAFTS, MAX_TRACE_DRAFTS, MemoryRecordingMediaStore,
  RECORDING_STATE_STORAGE_KEY, RECORDINGS_STORAGE_KEY,
  loadRecordingStatus, loadRecordingStore, persistRecordingSession,
} from "../src/lib/recording-drafts.ts";

const input = { tab: { id: 8, windowId: 2, url: "https://example.test/" }, userInitiated: true };
function harness() {
  const storage = createMemoryStorage();
  const sessionStorage = createMemoryStorage();
  const mediaStore = new MemoryRecordingMediaStore();
  const calls = { closed: 0, detached: 0, attached: 0, started: 0, removed: 0 };
  const deps: RecordingDeps = {
    storage, sessionStorage, mediaStore,
    offscreen: {
      async hasDocument() { return true; }, async ensureDocument() { calls.started++; },
      async closeDocument() { calls.closed++; }, async send() { return { ok: true }; },
    },
    permissions: {
      async contains() { return true; }, async request() { return true; },
      async remove() { calls.removed++; return true; },
    },
    debugger: {
      async attach() { calls.attached++; }, async detach() { calls.detached++; },
      async sendCommand() {}, onEvent() {}, onDetach() {},
    },
    tabCapture: { async getMediaStreamId() { return "stream"; } },
  };
  const manager = new RecordingManager(deps);
  return { manager, deps, calls, storage, sessionStorage, mediaStore };
}
function events(recordingId: string | null) {
  return {
    chunk: { type: MSG.recordingChunk, recordingId, mime: "video/webm", data_base64: btoa("abc"), seq: 1, size_bytes: 3 },
    done: { type: MSG.recordingCompleteEvent, recordingId, mime: "video/webm", width: 640, height: 480,
      duration_ms: 1000, fps: 30, frame_count: 30, size_bytes: 3, chunks: 1 },
  };
}

test("full video/trace stores reject new capture before opening a stream or debugger", async () => {
  const { manager, storage, calls } = harness();
  for (let i = 0; i < MAX_RECORDING_DRAFTS; i++) {
    const { chunk, done } = events((await manager.startRecording(input)).recording_id);
    await manager.handleOffscreenMessage(chunk);
    assert.equal((await manager.handleOffscreenMessage(done)).state, "ready");
  }
  for (let i = 0; i < MAX_TRACE_DRAFTS; i++) {
    await manager.startTrace(input);
    assert.equal((await manager.stopTrace()).state, "ready");
  }
  const before = await loadRecordingStore(storage);
  await assert.rejects(manager.startRecording(input), /limit/);
  await assert.rejects(manager.startTrace(input), /limit/);
  assert.equal(calls.started, MAX_RECORDING_DRAFTS);
  assert.equal(calls.attached, MAX_TRACE_DRAFTS);
  assert.deepEqual(await loadRecordingStore(storage), before);
});

test("concurrent starts, ordered chunks and completion persist exactly one complete video", async () => {
  const { manager, storage, mediaStore } = harness();
  const [start, other] = await Promise.allSettled([manager.startRecording(input), manager.startTrace(input)]);
  assert.ok(start.status === "fulfilled" && other.status === "rejected");
  const id = start.value.recording_id!;
  const { chunk, done } = events(id);
  const [, , result] = await Promise.all([
    manager.handleOffscreenMessage(chunk),
    manager.handleOffscreenMessage({ ...chunk, data_base64: btoa("def"), seq: 2 }),
    manager.handleOffscreenMessage({ ...done, size_bytes: 6, chunks: 2 }),
  ]);
  assert.equal(result.state, "ready");
  assert.equal((await loadRecordingStore(storage)).recordings[0]?.media.size_bytes, 6);
  assert.equal(await (await mediaStore.get(id))?.text(), "abcdef");
  assert.equal(await manager.activeSession(), null);
});

test("reentrant stop callbacks finish before a late lost reply without deleting committed media", async () => {
  const { manager, deps, mediaStore } = harness();
  const id = (await manager.startRecording(input)).recording_id!;
  const { chunk, done } = events(id);
  deps.offscreen!.send = async () => {
    await manager.handleOffscreenMessage(chunk);
    await manager.handleOffscreenMessage(done);
    throw new Error("Document closed");
  };
  assert.equal((await manager.stopRecording()).state, "ready");
  assert.equal(mediaStore.size(id), 3);
});

test("reload cancels after pending append; hash changes and unrelated tabs do not", async () => {
  const { manager, mediaStore, storage } = harness();
  const id = (await manager.startRecording(input)).recording_id!;
  assert.equal((await manager.handleTabNavigation(8, input.tab.url + "#next")).state, "recording");
  assert.equal((await manager.handleTabNavigation(7)).state, "recording");
  const { chunk, done } = events(id);
  const append = mediaStore.appendChunk.bind(mediaStore);
  mediaStore.appendChunk = async (...args) => { await setImmediate(); return append(...args); };
  await Promise.all([manager.handleOffscreenMessage(chunk), manager.handleTabNavigation(8, input.tab.url)]);
  await assert.rejects(manager.handleOffscreenMessage(done));
  assert.equal((await loadRecordingStatus(storage)).state, "idle");
  assert.equal(mediaStore.size(id), 0);
  assert.equal(await manager.activeSession(), null);
});

test("recovery checks document ownership, preserves processing and reconciles committed data", async () => {
  const { manager, deps, mediaStore, sessionStorage } = harness();
  const id = (await manager.startRecording(input)).recording_id!;
  const { chunk, done } = events(id);
  await manager.handleOffscreenMessage(chunk);
  await manager.stopRecording();
  const session = await manager.activeSession();
  const restarted = new RecordingManager(deps);
  assert.equal((await restarted.recover()).state, "processing");
  await restarted.handleOffscreenMessage(done);
  await persistRecordingSession(session, sessionStorage);
  deps.offscreen!.send = async () => ({ ok: false });
  const next = new RecordingManager(deps);
  assert.equal((await next.recover()).draft_id, id);
  assert.equal(mediaStore.size(id), 3);
  assert.equal(await next.activeSession(), null);
  const h = harness();
  await h.manager.startRecording(input);
  h.deps.offscreen!.send = async () => ({ ok: false });
  assert.equal((await new RecordingManager(h.deps).recover()).error?.code, "recording_interrupted");
});

for (const failure of [
  new DOMException("", "QuotaExceededError"),
  new DOMException("private details", "QuotaExceededError"),
  new DOMException("private details", "AbortError"),
  new DOMException("QuotaExceededError: private details", "UnknownError"),
  new Error("QuotaExceededError: private details"),
]) test(`recording append: ${failure.name} (${failure.message}) persists only safe diagnostics`, async () => {
  const { manager, storage, mediaStore, calls } = harness();
  const id = (await manager.startRecording(input)).recording_id!;
  const { chunk } = events(id);
  await manager.handleOffscreenMessage(chunk);
  mediaStore.appendChunk = async () => { throw failure; };
  const result = await manager.handleOffscreenMessage({ ...chunk, seq: 2 });
  const status = await loadRecordingStatus(storage);
  assert.equal(status.state, "error");
  assert.deepEqual(status.error, result.error);
  if (failure.name === "QuotaExceededError") {
    assert.deepEqual(status.error, { code: "recording_quota_exceeded", message: "Recording storage quota exceeded." });
    assert.equal(recordingStatusModel(status, "en").detail,
      "The browser storage limit was reached. This recording wasn’t saved. Try a shorter recording or free up space outside Atrium.");
    assert.equal(recordingStatusModel(status, "cs").detail,
      "Úložiště prohlížeče dosáhlo svého limitu. Nahrávka se neuložila. Zkuste kratší nahrávku nebo uvolněte místo mimo Atrium.");
  } else {
    assert.deepEqual(status.error, { code: "recording_chunk_failed", message: "Recording chunk failed." });
    assert.equal(recordingStatusModel(status, "en").detail, "Recording failed.");
    assert.equal(recordingStatusModel(status, "cs").detail, "Nahrávání selhalo.");
  }
  assert.equal(await manager.activeSession(), null);
  assert.equal(mediaStore.size(id), 0);
  assert.ok(calls.closed && calls.removed);
});

test("invalid sequence, final MIME or byte count and failed appends discard partial media", async () => {
  for (const failure of ["sequence", "mime", "size", "append", "metadata"]) {
    const { manager, mediaStore, storage, calls } = harness();
    const id = (await manager.startRecording({ ...input, attachTrace: true })).recording_id!;
    const { chunk, done } = events(id);
    if (failure === "sequence") chunk.seq = 2;
    if (failure === "mime") done.mime = "video/mp4";
    if (failure === "size") done.size_bytes++;
    if (failure === "append") mediaStore.appendChunk = async () => { throw new Error("quota"); };
    if (failure === "metadata") {
      const set = storage.set.bind(storage);
      storage.set = async values => {
        if (RECORDINGS_STORAGE_KEY in values) throw new Error("quota");
        return set(values);
      };
    }
    let status = await manager.handleOffscreenMessage(chunk);
    if (status.state !== "error") status = await manager.handleOffscreenMessage(done);
    assert.equal(status.state, "error", failure);
    assert.equal(await manager.activeSession(), null);
    assert.equal(mediaStore.size(id), 0);
    assert.equal((await loadRecordingStore(storage)).recordings.length, 0);
    assert.ok(calls.detached && calls.closed && calls.removed);
  }
});

test("failed start status writes release video and trace resources", async () => {
  for (const video of [false, true]) {
    const { manager, storage, calls } = harness();
    storage.set = async values => { if (RECORDING_STATE_STORAGE_KEY in values) throw new Error("quota"); };
    await assert.rejects(video ? manager.startRecording({ ...input, attachTrace: true }) : manager.startTrace(input));
    assert.equal(await manager.activeSession(), null);
    assert.ok(calls.detached);
    if (video) assert.ok(calls.removed && calls.closed);
  }
});

for (const cancel of [false, true]) test(`offscreen waits for final acknowledgement; cancel=${cancel}`, async () => {
  let acknowledge!: () => void;
  const ack = new Promise<void>(resolve => { acknowledge = resolve; });
  const sent: Array<Record<string, unknown>> = [];
  const recorder: MediaRecorderLike = {
    ondataavailable: null, onstop: null, onerror: null, start() {},
    stop() {
      this.ondataavailable?.({ data: new Blob(["last"], { type: "video/webm" }) });
      this.onstop?.();
    },
  };
  let listener!: Parameters<OffscreenRuntime["addListener"]>[0];
  const handler = createOffscreenHandler({
    addListener(fn) { listener = fn; },
    async sendMessage(message) {
      const raw = JSON.parse(JSON.stringify(message));
      sent.push(raw);
      if (raw.type === MSG.recordingChunk) await ack;
      return { ok: true };
    },
  }, { getUserMedia: async () => ({ getTracks: () => [] }), createRecorder: () => recorder, setTimer: () => 0 });
  listener({ type: MSG.recordingStatusGet }, {}, () => assert.fail("offscreen answered worker traffic"));
  const recordingId = "test";
  handler.handleMessage({ type: MSG.offscreenRecordingStart, recordingId, streamId: "stream" });
  await setImmediate();
  assert.equal(handler.handleMessage({ type: MSG.offscreenRecordingCancel, recordingId: "other" }).ok, false);
  handler.handleMessage({ type: MSG.offscreenRecordingStop, recordingId });
  await setImmediate();
  assert.deepEqual(sent.map(m => m.type), [MSG.recordingChunk]);
  if (cancel) assert.ok(handler.handleMessage({ type: MSG.offscreenRecordingCancel, recordingId }).ok);
  acknowledge();
  await setImmediate();
  assert.equal(sent.length, cancel ? 1 : 2);
  if (!cancel) {
    assert.equal(sent[1]?.recordingId, recordingId);
    assert.equal(sent[1]?.type, MSG.recordingCompleteEvent);
    assert.equal(sent[1]?.size_bytes, 4);
  }
});

test("trace bursts update live counts without per-event writes or accepting unsourced actions", async () => {
  const { manager, storage } = harness();
  await manager.startTrace(input);
  const set = storage.set.bind(storage);
  let writes = 0;
  storage.set = async values => { writes++; return set(values); };
  for (let i = 0; i < 30; i++) {
    manager.handleActionMessage({ type: MSG.traceAction, kind: "click", target: "button" }, 8);
    manager.handleActionMessage({ type: MSG.traceAction, kind: "click", target: "ignored" });
  }
  await setImmediate();
  assert.equal(writes, 0);
  assert.equal((await manager.getStatus()).trace_entries.actions, 30);
  await manager.stopTrace();
  assert.equal((await loadRecordingStore(storage)).traces[0]?.trace.actions.length, 30);
});

test("failed offscreen chunk delivery suppresses completion and releases tracks", async () => {
  const sent: string[] = [];
  let stopped = false;
  const recorder: MediaRecorderLike = {
    ondataavailable: null, onstop: null, onerror: null, start() {}, stop() { this.onstop?.(); },
  };
  const handler = createOffscreenHandler({
    addListener() {},
    async sendMessage(message) {
      const { type } = message as { type: string };
      sent.push(type);
      if (type === MSG.recordingChunk) throw new Error("message channel closed");
    },
  }, {
    getUserMedia: async () => ({ getTracks: () => [{ stop() { stopped = true; } }] }),
    createRecorder: () => recorder, setTimer: () => 0,
  });
  const recordingId = "test";
  handler.handleMessage({ type: MSG.offscreenRecordingStart, recordingId, streamId: "stream" });
  await setImmediate();
  recorder.ondataavailable?.({ data: new Blob(["bytes"], { type: "video/webm" }) });
  handler.handleMessage({ type: MSG.offscreenRecordingStop, recordingId });
  await setImmediate();
  assert.deepEqual(sent, [MSG.recordingChunk, MSG.recordingErrorEvent]);
  assert.ok(stopped);
});

test("session cleanup failure cannot expose committed bytes to stale cancellation", async () => {
  const { manager, mediaStore, sessionStorage, storage } = harness();
  const id = (await manager.startRecording(input)).recording_id!;
  const { chunk, done } = events(id);
  await manager.handleOffscreenMessage(chunk);
  sessionStorage.remove = sessionStorage.set = async () => { throw new Error("unavailable"); };
  const ready = await manager.handleOffscreenMessage(done);
  assert.equal(ready.state, "ready");
  assert.ok(ready.warnings.includes("session_cleanup_failed"));
  assert.equal((await manager.cancelRecording()).state, "ready");
  await assert.rejects(manager.handleOffscreenMessage({ type: MSG.recordingErrorEvent, recordingId: id }));
  assert.equal((await loadRecordingStore(storage)).recordings[0]?.draft_id, id);
  assert.equal(mediaStore.size(id), 3);
});

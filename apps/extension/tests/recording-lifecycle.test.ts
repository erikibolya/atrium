import test from "node:test";
import assert from "node:assert/strict";
import { setImmediate } from "node:timers/promises";
import { RecordingManager, type RecordingDeps } from "../src/background/recording.ts";
import { createOffscreenHandler, type OffscreenRuntime } from "../src/offscreen/offscreen.ts";
import { RECORDING_PROBE, type MediaRecorderLike } from "../src/offscreen/recorder-core.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { MSG } from "../src/lib/messages.ts";
import { recordingStatusModel } from "../src/sidepanel/record-model.ts";
import {
  MAX_RECORDING_DRAFTS, MAX_TRACE_DRAFTS, MemoryRecordingMediaStore,
  RECORDING_STATE_STORAGE_KEY, RECORDINGS_STORAGE_KEY,
  loadRecordingStatus, loadRecordingStore, persistRecordingSession,
} from "../src/lib/recording-drafts.ts";

const input = { tab: { id: 8, windowId: 2, url: "https://example.test/" }, userInitiated: true };
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((success, failure) => { resolve = success; reject = failure; });
  return { promise, resolve, reject };
}

function harness() {
  const storage = createMemoryStorage();
  const sessionStorage = createMemoryStorage();
  const mediaStore = new MemoryRecordingMediaStore();
  const calls = { closed: 0, detached: 0, attached: 0, started: 0, removed: 0 };
  const deps: RecordingDeps = {
    storage, sessionStorage, mediaStore,
    offscreen: {
      async hasDocument() { return true; }, async ensureDocument() { calls.started++; },
      async closeDocument() { calls.closed++; },
      async send(message) {
        return { ok: true, captureStopped: (message as { type: string }).type === MSG.offscreenRecordingStop };
      },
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
      duration_ms: 1000, playback_ms: 1000, stop_reason: "user", truncated: false, size_bytes: 3, chunks: 1 },
  };
}

for (const pending of [false, true]) {
  test(`completion without a confirmed track release is discarded (stop pending: ${pending})`, async () => {
    const { manager, deps, calls, mediaStore, storage } = harness();
    const id = (await manager.startRecording({ ...input, attachTrace: true })).recording_id!;
    const { chunk, done } = events(id);
    await manager.handleOffscreenMessage(chunk);
    const gate = deferred<{ ok: boolean; captureStopped: boolean }>();
    deps.offscreen!.send = async (message) => (message as { type: string }).type === MSG.offscreenRecordingStop
      ? gate.promise : { ok: true };
    const requested = pending ? manager.stopRecording(id) : null;
    const result = await manager.handleOffscreenMessage({ ...done, media_revision: await mediaStore.revision(id) });
    gate.resolve({ ok: true, captureStopped: true });
    if (requested) assert.equal((await requested).state, "error");
    assert.equal(result.error?.code, "recording_stop_failed");
    assert.equal((await loadRecordingStatus(storage)).state, "error");
    assert.equal(await manager.activeSession(), null);
    assert.equal(mediaStore.size(id), 0);
    assert.equal((await loadRecordingStore(storage)).recordings.length, 0);
    assert.ok(calls.closed && calls.detached && calls.removed);
  });
}

test("full video/trace stores reject new capture before opening a stream or debugger", async () => {
  const { manager, storage, calls } = harness();
  for (let i = 0; i < MAX_RECORDING_DRAFTS; i++) {
    const { chunk, done } = events((await manager.startRecording(input)).recording_id);
    await manager.handleOffscreenMessage(chunk);
    await manager.stopRecording();
    const media_revision = await manager.mediaStore.revision(done.recordingId!);
    assert.equal((await manager.handleOffscreenMessage({ ...done, media_revision })).state, "ready");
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
  const second = deferred<string | null>();
  const append = mediaStore.appendChunk.bind(mediaStore);
  mediaStore.appendChunk = async (...args) => {
    const total = await append(...args);
    if (total === 6) second.resolve(await mediaStore.revision(id));
    return total;
  };
  const [, , , result] = await Promise.all([
    manager.handleOffscreenMessage(chunk),
    manager.handleOffscreenMessage({ ...chunk, data_base64: btoa("def"), seq: 2 }),
    manager.handleOffscreenMessage({ type: MSG.recordingStateEvent, recordingId: id,
      state: "stopping", captureStopped: true }),
    second.promise.then(media_revision =>
      manager.handleOffscreenMessage({ ...done, media_revision, size_bytes: 6, chunks: 2 })),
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
    await manager.handleOffscreenMessage({ type: MSG.recordingStateEvent, recordingId: id,
      state: "stopping", captureStopped: true });
    await manager.handleOffscreenMessage(chunk);
    await manager.handleOffscreenMessage({ ...done, media_revision: await mediaStore.revision(id) });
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

test("worker distinguishes a fragment change from loading the same fragment again", async t => {
  const { manager, calls } = harness();
  await manager.startRecording({ ...input, attachTrace: true });
  let update!: (id: number, change: object, tab: object) => void;
  const previous = globalThis.chrome;
  t.after(() => { globalThis.chrome = previous; });
  Object.assign(globalThis, { chrome: {
    runtime: {}, storage: { local: createMemoryStorage(), session: createMemoryStorage() },
    tabs: { onUpdated: { addListener(fn: typeof update) { update = fn; } } },
  } });
  const navigate = manager.handleTabNavigation.bind(manager);
  t.mock.method(RecordingManager.prototype, "handleTabNavigation", navigate);
  await import("../src/background.ts");
  const url = input.tab.url + "#next";
  update(8, { url }, { url });
  update(8, { url: input.tab.url }, input.tab);
  update(8, { url }, { url });
  await setImmediate();
  assert.equal((await manager.getStatus()).state, "recording");
  update(8, { status: "loading" }, { url });
  await setImmediate();
  assert.equal((await manager.getStatus()).state, "idle");
  assert.ok(calls.closed && calls.detached);
});

for (const loss of ["panel", "tab", "navigation", "reload", "restart"]) {
  test(`confirmed track release preserves final delivery after ${loss}`, async () => {
    const { manager, deps, mediaStore, storage, calls } = harness();
    const recordingId = (await manager.startRecording({ ...input, attachTrace: true })).recording_id!;
    const { chunk, done } = events(recordingId);
    await manager.handleOffscreenMessage(chunk);
    // Cover a stop reply before the event, a timer-only stop and a worker restart.
    if (loss === "panel") deps.offscreen!.send = async () => ({ ok: true, captureStopped: true });
    if (loss !== "tab") await manager.stopRecording();
    if (loss !== "panel") await manager.handleOffscreenMessage({ type: MSG.recordingStateEvent, recordingId,
      state: "stopping", captureStopped: true });
    assert.ok(calls.detached);
    let active = manager;
    if (loss === "restart") {
      deps.offscreen!.send = async () => ({ ok: true, captureStopped: true });
      active = new RecordingManager(deps);
      await active.recover();
    }
    if (loss === "panel" || loss === "restart") await active.handlePanelClosed();
    else if (loss === "tab") await active.handleTabClosed(8);
    else await active.handleTabNavigation(8, input.tab.url + (loss === "reload" ? "" : "other"));
    assert.equal((await loadRecordingStatus(storage)).state, "processing");
    assert.equal(calls.closed, 0);
    await active.handleOffscreenMessage({ ...chunk, seq: 2 });
    await active.handleOffscreenMessage({ ...done, size_bytes: 6, chunks: 2,
      media_revision: await mediaStore.revision(recordingId) });
    assert.equal((await loadRecordingStatus(storage)).state, "ready");
    assert.equal((await loadRecordingStore(storage)).recordings[0]?.draft_id, recordingId);
    assert.equal(await (await mediaStore.get(recordingId))?.text(), "abcabc");
    assert.ok(calls.closed && calls.removed);
  });
}

test("panel loss while the stop command is pending closes capture before a late reply", async () => {
  const { manager, deps, calls, mediaStore } = harness();
  const id = (await manager.startRecording({ ...input, attachTrace: true })).recording_id!;
  await manager.handleOffscreenMessage(events(id).chunk);
  const pending = deferred<{ ok: boolean; captureStopped: boolean }>();
  const requested = deferred<void>();
  deps.offscreen!.send = async message => {
    if ((message as { type: string }).type !== MSG.offscreenRecordingStop) return { ok: true };
    requested.resolve();
    return pending.promise;
  };
  const stop = manager.stopRecording();
  await requested.promise;
  assert.equal((await manager.getStatus()).state, "processing");
  assert.equal((await manager.handlePanelClosed()).state, "idle");
  assert.ok(calls.closed && calls.detached && calls.removed);
  assert.equal(mediaStore.size(id), 0);
  pending.resolve({ ok: true, captureStopped: true });
  assert.equal((await stop).state, "idle");
});

for (const command of ["start", "stop"] as const) {
  test(`lost ${command} reply cleans up the latest acknowledged media revision`, async () => {
    const { manager, deps, calls, mediaStore, storage } = harness();
    const started = command === "stop" ? (await manager.startRecording(input)).recording_id! : null;
    if (started) await manager.handleOffscreenMessage(events(started).chunk);
    const gate = deferred<never>();
    const request = deferred<string>();
    deps.offscreen!.send = async message => {
      const { type, recordingId } = message as { type: string; recordingId: string };
      if (type === MSG.offscreenRecordingCancel) return { ok: true };
      request.resolve(recordingId);
      return gate.promise;
    };
    const pending = started ? manager.stopRecording(started) : manager.startRecording(input);
    const id = await request.promise;
    await manager.handleOffscreenMessage({ ...events(id).chunk, seq: started ? 2 : 1 });
    assert.equal(mediaStore.size(id), started ? 6 : 3);
    gate.reject(new Error("Port closed"));
    await assert.rejects(pending, { code: started ? "recording_stop_failed" : "recording_unavailable" });
    assert.equal((await loadRecordingStatus(storage)).state, "error");
    assert.equal(await manager.activeSession(), null);
    assert.equal(mediaStore.size(id), 0);
    assert.ok(calls.closed && calls.removed);
  });
}

for (const action of ["start", "stop", "recover"] as const) {
  test(`an unresponsive offscreen document cannot keep the tab shared during ${action}`, async t => {
    const { manager, deps, calls, mediaStore, storage } = harness();
    const started = action === "start" ? null : (await manager.startRecording(input)).recording_id!;
    if (started) await manager.handleOffscreenMessage(events(started).chunk);
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const reply = deferred<{ ok: boolean; captureStopped: boolean }>();
    deps.offscreen!.send = async message => (message as { type: string }).type === MSG.offscreenRecordingCancel
      ? { ok: true } : reply.promise;
    const current = action === "recover" ? new RecordingManager(deps) : manager;
    const pending = (action === "recover" ? current.recover() :
      started ? current.stopRecording(started) : current.startRecording(input)).catch(error => error);
    await setImmediate();
    t.mock.timers.tick(5_000);
    await setImmediate();
    try {
      assert.equal((await loadRecordingStatus(storage)).state, "error");
      assert.equal(await current.activeSession(), null);
      if (started) assert.equal(mediaStore.size(started), 0);
      assert.ok(calls.closed && calls.removed);
    } finally {
      reply.resolve({ ok: true, captureStopped: true });
      await pending;
    }
    assert.equal((await current.getStatus()).state, "error");
    assert.equal((await loadRecordingStore(storage)).recordings.length, 0);
  });
}

test("a confirmed stopping event preserves delivery even if the command port closes first", async () => {
  const { manager, deps, mediaStore, storage } = harness();
  const id = (await manager.startRecording(input)).recording_id!;
  const { chunk, done } = events(id);
  const reply = deferred<never>();
  deps.offscreen!.send = async () => reply.promise;
  const pending = manager.stopRecording(id);
  await manager.handleOffscreenMessage({ type: MSG.recordingStateEvent, recordingId: id,
    state: "stopping", captureStopped: true });
  reply.reject(new Error("Port closed"));
  assert.equal((await pending).state, "processing");
  await manager.handleOffscreenMessage(chunk);
  assert.equal((await manager.handleOffscreenMessage({ ...done, media_revision: await mediaStore.revision(id) })).state, "ready");
  assert.equal((await loadRecordingStore(storage)).recordings[0]?.draft_id, id);
});

for (const blocked of ["debugger", "actions", "storage"]) {
  test(`Stop reaches the video track before waiting for ${blocked}`, async () => {
    const { manager, deps, storage, mediaStore } = harness();
    const recordingId = (await manager.startRecording({ ...input, attachTrace: true })).recording_id!;
    const { chunk, done } = events(recordingId);
    await manager.handleOffscreenMessage(chunk);
    const gate = deferred<void>();
    const entered = deferred<void>();
    const block = async () => { entered.resolve(); await gate.promise; };
    if (blocked === "debugger") deps.debugger!.detach = block;
    if (blocked === "actions") deps.stopActionTrace = block;
    if (blocked === "storage") {
      const set = storage.set.bind(storage);
      storage.set = async values => {
        if (RECORDING_STATE_STORAGE_KEY in values) await block();
        await set(values);
      };
    }
    const commands: unknown[] = [];
    deps.offscreen!.send = async message => {
      commands.push(message);
      return { ok: true, captureStopped: true };
    };
    const stopped = manager.stopRecording(recordingId);
    await entered.promise;
    try {
      assert.deepEqual([...commands], [{ type: MSG.offscreenRecordingStop, recordingId }]);
      manager.handleActionMessage({ type: MSG.traceAction, kind: "click", target: "too late" }, 8);
    } finally {
      gate.resolve();
    }
    assert.equal((await stopped).state, "processing");
    const media_revision = await mediaStore.revision(recordingId);
    assert.equal((await manager.handleOffscreenMessage({ ...done, media_revision })).state, "ready");
    assert.deepEqual((await loadRecordingStore(storage)).recordings[0]?.trace?.actions, []);
  });
}

for (const stopped of [false, undefined]) {
  for (const source of ["reply", "event"]) {
    test(`Stop without track release aborts immediately (${source}, captureStopped: ${stopped})`, async () => {
      const { manager, deps, calls, mediaStore, storage } = harness();
      const recordingId = (await manager.startRecording({ ...input, attachTrace: true })).recording_id!;
      const { chunk, done } = events(recordingId);
      await manager.handleOffscreenMessage(chunk);
      const media_revision = await mediaStore.revision(recordingId);
      if (source === "reply") {
        deps.offscreen!.send = async () => ({ ok: true, captureStopped: stopped });
        await assert.rejects(manager.stopRecording(recordingId), { code: "recording_stop_failed" });
      } else {
        await manager.handleOffscreenMessage({ type: MSG.recordingStateEvent, recordingId,
          state: "stopping", captureStopped: stopped });
      }
      assert.equal((await loadRecordingStatus(storage)).error?.code, "recording_stop_failed");
      assert.ok(calls.closed && calls.detached && calls.removed);
      assert.equal(await manager.activeSession(), null);
      assert.equal(await mediaStore.get(recordingId), null);
      await assert.rejects(manager.handleOffscreenMessage({ ...done, media_revision }));
      assert.equal((await loadRecordingStore(storage)).recordings.length, 0);
    });
  }
}

test("a worker that cannot reconnect the last panel must end live sharing on recovery", async () => {
  const { manager, deps, calls, storage, mediaStore } = harness();
  const id = (await manager.startRecording({ ...input, attachTrace: true })).recording_id!;
  await manager.handleOffscreenMessage(events(id).chunk);
  const restarted = new RecordingManager({ ...deps, hasRecordingPanel: async () => false });
  assert.equal((await restarted.recover()).state, "idle");
  assert.equal(await restarted.activeSession(), null);
  assert.equal(await mediaStore.get(id), null);
  assert.equal((await loadRecordingStore(storage)).recordings.length, 0);
  assert.ok(calls.closed && calls.detached && calls.removed);
});

for (const video of [false, true]) {
  test(`${video ? "video" : "trace"} must not start when the panel closes during tab verification`, async () => {
    const { deps, calls } = harness();
    let panel = true;
    const manager = new RecordingManager({ ...deps, hasRecordingPanel: async () => panel });
    const request = { ...input, verifyTarget: async () => { panel = false; } };
    await assert.rejects(video ? manager.startRecording(request) : manager.startTrace(request),
      { code: "consent_required" });
    assert.equal(await manager.activeSession(), null);
    assert.equal(calls.attached, 0);
    if (video) assert.ok(calls.closed && calls.removed);
  });
}

test("processing without track confirmation is cancelled; explicit cancel and errors still discard", async () => {
  for (const action of ["panel", "reload", "cancel", "error"]) {
    const { manager, calls, mediaStore } = harness();
    const recordingId = (await manager.startRecording({ ...input, attachTrace: true })).recording_id!;
    await manager.handleOffscreenMessage(events(recordingId).chunk);
    await manager.stopRecording();
    await manager.handleOffscreenMessage({ type: MSG.recordingStateEvent, recordingId,
      state: "stopping", captureStopped: action === "cancel" || action === "error" });
    if (action === "panel") await manager.handlePanelClosed();
    if (action === "reload") await manager.handleTabNavigation(8, input.tab.url);
    if (action === "cancel") await manager.cancelRecording();
    if (action === "error") await manager.handleOffscreenMessage({ type: MSG.recordingErrorEvent, recordingId });
    assert.equal(await manager.activeSession(), null);
    assert.equal(mediaStore.size(recordingId), 0);
    assert.ok(calls.closed && calls.detached && calls.removed);
  }
});

test("recovery checks document ownership, preserves processing and reconciles committed data", async () => {
  const { manager, deps, mediaStore, sessionStorage } = harness();
  const id = (await manager.startRecording(input)).recording_id!;
  const { chunk, done } = events(id);
  await manager.handleOffscreenMessage(chunk);
  await manager.stopRecording();
  const session = await manager.activeSession();
  deps.offscreen!.send = async () => ({ ok: true, captureStopped: true });
  const restarted = new RecordingManager(deps);
  assert.equal((await restarted.recover()).state, "processing");
  await restarted.handleOffscreenMessage({ ...done, duration_ms: 2545, media_revision: await mediaStore.revision(id) });
  await persistRecordingSession(session, sessionStorage);
  deps.offscreen!.send = async () => ({ ok: false });
  const next = new RecordingManager(deps);
  const recovered = await next.recover();
  assert.equal(recovered.draft_id, id);
  assert.equal(recovered.elapsed_ms, 2545);
  assert.ok(recovered.warnings.includes("recording_timeline_difference:1000"));
  assert.equal(mediaStore.size(id), 3);
  assert.equal(await next.activeSession(), null);
  const h = harness();
  await h.manager.startRecording(input);
  h.deps.offscreen!.send = async () => ({ ok: false });
  assert.equal((await new RecordingManager(h.deps).recover()).error?.code, "recording_interrupted");
});

for (const stopped of [false, undefined]) {
  test(`recovery must close a stream left live after Stop (captureStopped: ${stopped})`, async () => {
    const { manager, deps, mediaStore, storage, calls } = harness();
    const recordingId = (await manager.startRecording({ ...input, attachTrace: true })).recording_id!;
    const { chunk, done } = events(recordingId);
    await manager.handleOffscreenMessage(chunk);
    const media_revision = await mediaStore.revision(recordingId);
    await manager.stopRecording();
    const commands: unknown[] = [];
    deps.offscreen!.send = async command => {
      commands.push(command);
      return { ok: true, captureStopped: stopped };
    };
    const restarted = new RecordingManager(deps);
    assert.equal((await restarted.recover()).error?.code, "recording_interrupted");
    assert.deepEqual(commands, [
      { type: RECORDING_PROBE, recordingId },
      { type: MSG.offscreenRecordingCancel, recordingId },
    ]);
    assert.ok(calls.closed && calls.detached && calls.removed);
    assert.equal(await restarted.activeSession(), null);
    assert.equal(await mediaStore.get(recordingId), null);
    await assert.rejects(restarted.handleOffscreenMessage({ ...done, media_revision }));
    assert.equal((await loadRecordingStore(storage)).recordings.length, 0);
    assert.equal((await loadRecordingStatus(storage)).state, "error");
  });
}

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
    if (status.state !== "error") {
      await manager.stopRecording(id);
      status = await manager.handleOffscreenMessage({ ...done, media_revision: await mediaStore.revision(id) });
      if (failure === "metadata") assert.equal(status.error?.code, "recording_finalize_failed");
    }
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

function fakeVideo(stop: () => void = () => {}) {
  const track = { kind: "video", stop, getSettings: () => ({ width: 1920, height: 1080 }) };
  return { getTracks: () => [track] };
}
const inspected = { width: 640, height: 480, media_revision: "018f4030-5234-7908-8934-0123456789ab", playback_ms: 915 };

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
  let now = 100;
  let probes = 0;
  const handler = createOffscreenHandler({
    addListener(fn) { listener = fn; },
    async sendMessage(message) {
      const raw = JSON.parse(JSON.stringify(message));
      sent.push(raw);
      if (raw.type === MSG.recordingChunk) await ack;
      const done = raw.type === MSG.recordingCompleteEvent;
      return { ok: true, status: { kind: "video", recording_id: raw.recordingId, error: null,
        state: done ? "ready" : "processing", draft_id: done ? raw.recordingId : null } };
    },
  }, {
    getUserMedia: async () => fakeVideo(), createRecorder: () => recorder, setTimer: () => 0, nowMs: () => now,
    inspectRecording: async () => { probes++; return inspected; },
  });
  listener({ type: MSG.recordingStatusGet }, {}, () => assert.fail("offscreen answered worker traffic"));
  const recordingId = "test";
  handler.handleMessage({ type: MSG.offscreenRecordingStart, recordingId, streamId: "stream" });
  await setImmediate();
  now += 1000;
  assert.equal(handler.handleMessage({ type: MSG.offscreenRecordingCancel, recordingId: "other" }).ok, false);
  listener({ type: RECORDING_PROBE, recordingId }, {}, reply =>
    assert.deepEqual(reply, { ok: true, captureStopped: false }));
  listener({ type: MSG.offscreenRecordingStop, recordingId }, {}, reply =>
    assert.deepEqual(reply, { ok: true, captureStopped: true }));
  await setImmediate();
  assert.deepEqual(sent.map(m => m.type), [MSG.recordingStateEvent, MSG.recordingChunk]);
  assert.equal(sent[0]?.state, "stopping");
  assert.equal(sent[0]?.captureStopped, true);
  assert.deepEqual(handler.handleMessage({ type: RECORDING_PROBE, recordingId }), { ok: true, captureStopped: true });
  assert.equal(probes, 0);
  if (cancel) assert.ok(handler.handleMessage({ type: MSG.offscreenRecordingCancel, recordingId }).ok);
  acknowledge();
  await setImmediate();
  assert.equal(probes, cancel ? 0 : 1);
  assert.equal(sent.length, cancel ? 2 : 3);
  if (!cancel) {
    assert.equal(sent[2]?.recordingId, recordingId);
    assert.equal(sent[2]?.type, MSG.recordingCompleteEvent);
    assert.equal(sent[2]?.size_bytes, 4);
    assert.equal(sent[2]?.media_revision, inspected.media_revision);
    assert.equal(sent[2]?.width, 640);
    assert.equal(sent[2]?.height, 480);
    assert.equal(sent[2]?.duration_ms, 1000);
    assert.equal(sent[2]?.playback_ms, 915);
    assert.equal("fps" in sent[2]!, false);
    assert.equal("frame_count" in sent[2]!, false);
  }
});

for (const action of ["cancel", "failure"]) test(`offscreen ${action} during inspection cannot publish a draft`, async () => {
  const sent: string[] = [];
  const pending = deferred<typeof inspected>();
  const started = deferred<AbortSignal>();
  let now = 100;
  const recorder: MediaRecorderLike = {
    ondataavailable: null, onstop: null, onerror: null, start() {},
    stop() {
      this.ondataavailable?.({ data: new Blob(["bytes"], { type: "video/webm" }) });
      this.onstop?.();
    },
  };
  const handler = createOffscreenHandler({
    addListener() {},
    async sendMessage(message) {
      sent.push((message as { type: string }).type);
      return { ok: true, status: { kind: "video", recording_id: recordingId, state: "processing", error: null } };
    },
  }, {
    getUserMedia: async () => fakeVideo(), createRecorder: () => recorder, setTimer: () => 0, nowMs: () => now,
    inspectRecording: async (_result, _config, signal) => { started.resolve(signal); return pending.promise; },
  });
  const recordingId = "test";
  handler.handleMessage({ type: MSG.offscreenRecordingStart, recordingId, streamId: "stream" });
  await setImmediate();
  now += 1000;
  handler.handleMessage({ type: MSG.offscreenRecordingStop, recordingId });
  await setImmediate();
  assert.deepEqual([...sent], [MSG.recordingStateEvent, MSG.recordingChunk]);
  const signal = await started.promise;
  assert.equal(signal.aborted, false);
  if (action === "cancel") {
    assert.ok(handler.handleMessage({ type: MSG.offscreenRecordingCancel, recordingId }).ok);
    pending.resolve(inspected);
  } else pending.reject(new Error("decoder failure"));
  await setImmediate();
  assert.equal(signal.aborted, true);
  assert.equal(sent.includes(MSG.recordingCompleteEvent), false);
  assert.equal(sent.includes(MSG.recordingErrorEvent), action === "failure");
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
    getUserMedia: async () => fakeVideo(() => { stopped = true; }),
    createRecorder: () => recorder, setTimer: () => 0, nowMs: () => stopped ? 1000 : 100,
  });
  const recordingId = "test";
  handler.handleMessage({ type: MSG.offscreenRecordingStart, recordingId, streamId: "stream" });
  await setImmediate();
  recorder.ondataavailable?.({ data: new Blob(["bytes"], { type: "video/webm" }) });
  await setImmediate();
  assert.equal(handler.handleMessage({ type: MSG.offscreenRecordingStop, recordingId }).ok, false);
  assert.deepEqual(sent, [MSG.recordingChunk, MSG.recordingErrorEvent]);
  assert.ok(stopped);
});

test("session cleanup failure cannot expose committed bytes to stale cancellation", async () => {
  const { manager, mediaStore, sessionStorage, storage } = harness();
  const id = (await manager.startRecording(input)).recording_id!;
  const { chunk, done } = events(id);
  await manager.handleOffscreenMessage(chunk);
  await manager.stopRecording(id);
  sessionStorage.remove = sessionStorage.set = async () => { throw new Error("unavailable"); };
  const ready = await manager.handleOffscreenMessage({ ...done, media_revision: await mediaStore.revision(id) });
  assert.equal(ready.state, "ready");
  assert.ok(ready.warnings.includes("session_cleanup_failed"));
  assert.equal((await manager.cancelRecording()).state, "ready");
  await assert.rejects(manager.handleOffscreenMessage({ type: MSG.recordingErrorEvent, recordingId: id }));
  assert.equal((await loadRecordingStore(storage)).recordings[0]?.draft_id, id);
  assert.equal(mediaStore.size(id), 3);
});

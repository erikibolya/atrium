import test from "node:test";
import assert from "node:assert/strict";
import { resolveObjectURL } from "node:buffer";
import { setImmediate } from "node:timers/promises";
import { MemoryRecordingMediaStore } from "../src/lib/recording-drafts.ts";
import { inspectRecording } from "../src/offscreen/inspect.ts";
import { DEFAULT_RECORDING_CONFIG, type RecordingResult } from "../src/offscreen/recorder-core.ts";
import { IDS } from "./helpers.ts";

class Player extends EventTarget {
  src = "";
  readyState = 1;
  videoWidth = 640;
  videoHeight = 480;
  duration = Infinity;
  released = false;
  paused = false;
  pause() { this.paused = true; }
  removeAttribute(name: string) { if (name === "src") this.src = ""; }
  load() { this.released = !this.src; }
  event(type: string) { this.dispatchEvent(new Event(type)); }
}

async function setup() {
  const result: RecordingResult = {
    recording_id: IDS.draft, mime: "video/webm", recorder_mime: "video/webm;codecs=vp8",
    width: 1920, height: 1080, size_bytes: 3, duration_ms: 500, chunks: 1,
    stop_reason: "user", truncated: false, warnings: [],
  };
  const config = { ...DEFAULT_RECORDING_CONFIG };
  const store = new MemoryRecordingMediaStore();
  const blob = new Blob(["abc"], { type: result.mime });
  await store.put(result.recording_id, blob);
  const revision = await store.revision(result.recording_id);
  const player = new Player();
  const controller = new AbortController();
  const inspect = () => inspectRecording(result, config, controller.signal, store, () => player as unknown as HTMLVideoElement);
  return { inspect, player, store, controller, result, revision, config };
}

test("the first decoded frame sets the stored geometry, and metadata alone never completes", async () => {
  const { inspect, player, revision } = await setup();
  const promise = inspect();
  await setImmediate();
  const url = player.src;
  assert.equal(await resolveObjectURL(url)?.text(), "abc");
  player.event("loadedmetadata");
  await setImmediate();
  assert.equal(player.released, false);
  player.readyState = 2;
  player.event("loadeddata");
  assert.deepEqual(await promise, { width: 640, height: 480, media_revision: revision, playback_ms: null });
  assert.equal(resolveObjectURL(url), undefined);
  assert.ok(player.paused && player.released);
});

test("a finite playback range comes from the decoded file while the stop clock stays independent", async () => {
  const { inspect, player, result } = await setup();
  const promise = inspect();
  await setImmediate();
  player.duration = 0.387;
  player.readyState = 2;
  player.event("loadeddata");
  assert.equal((await promise).playback_ms, 387);
  assert.equal(result.duration_ms, 500);
  assert.ok(player.paused && player.released);
});

// Streaming EBML header, default 1 ms scale, one VP8 track, unknown-size
// cluster and a single unlaced frame. The fake player only tests the handoff.
function streamingFrame(pts: number): Blob {
  const header = Buffer.from(
    "1a45dfa3874282847765626d18538067ff1549a966801654ae6b97ae95d781018381018685565f565038e086b08140ba8130" +
    "1f43b675ffe783", "hex");
  return new Blob([header, Uint8Array.of(pts >> 16, pts >> 8, pts, 0xa3, 0x85, 0x81, 0, 0, 0x80, 1)],
    { type: "video/webm" });
}

for (const pts of [0, 118_355, 120_000, 120_001]) {
  test(`streaming WebM at ${pts} ms uses a positive endpoint only and checks the cap`, async () => {
    const { inspect, player, store, result } = await setup();
    const blob = streamingFrame(pts);
    result.size_bytes = blob.size;
    await store.put(result.recording_id, blob);
    const promise = inspect();
    await setImmediate();
    player.readyState = 2;
    player.event("loadeddata");
    if (pts > 120_000) await assert.rejects(promise, /duration cap/);
    else assert.equal((await promise).playback_ms, pts || null);
    assert.ok(player.paused && player.released);
  });
}

test("streaming inspection passes a measured frame interval through with the same revision", async () => {
  const { inspect, player, store, result } = await setup();
  const blob = new Blob([streamingFrame(325), Uint8Array.of(0xa3, 0x85, 0x81, 5, 150, 0x80, 1)],
    { type: result.mime });
  result.size_bytes = blob.size;
  await store.put(result.recording_id, blob);
  const revision = await store.revision(result.recording_id);
  const promise = inspect();
  await setImmediate();
  player.readyState = 2;
  player.event("loadeddata");
  assert.deepEqual(await promise, {
    width: 640, height: 480, media_revision: revision, playback_ms: 1755,
    frame_gap: { start_ms: 325, end_ms: 1755 },
  });
});

test("the WebM reader runs inside the same abort deadline and revision checks as decoding", async ctx => {
  ctx.mock.timers.enable({ apis: ["setTimeout"] });
  for (const timeout of [false, true]) {
    const { inspect, player, store, result } = await setup();
    const blob = streamingFrame(120);
    result.size_bytes = blob.size;
    const slice = blob.slice.bind(blob);
    let reading!: () => void;
    let release!: () => void;
    const started = new Promise<void>(resolve => { reading = resolve; });
    const blocked = new Promise<void>(resolve => { release = resolve; });
    blob.slice = (start, end) => {
      const piece = slice(start, end);
      const read = piece.arrayBuffer.bind(piece);
      piece.arrayBuffer = async () => { reading(); await blocked; return read(); };
      return piece;
    };
    store.get = async () => blob;
    const rejected = assert.rejects(inspect(), timeout ? /inspection stopped/ : /changed during inspection/);
    await setImmediate();
    player.readyState = 2;
    player.event("loadeddata");
    await started;
    assert.ok(player.paused && player.released);
    if (timeout) ctx.mock.timers.tick(10_000);
    else await store.put(result.recording_id, streamingFrame(121));
    release();
    await rejected;
  }
});

for (const fault of ["over width", "over height", "fractional", "zero", "late resize", "source", "not playable",
  "cancel", "timeout", "error", "duration", "revision"]) {
  test(`invalid or unconfirmed video (${fault}) is discarded and its local URL revoked`, async ctx => {
    const { inspect, player, controller, store, config, result } = await setup();
    if (fault === "timeout") ctx.mock.timers.enable({ apis: ["setTimeout"] });
    config.maxWidth = 800;
    config.maxHeight = 600;
    const rejected = assert.rejects(inspect());
    await setImmediate();
    const url = player.src;
    assert.ok(resolveObjectURL(url));
    if (fault === "revision") {
      await store.put(result.recording_id, new Blob(["xyz"], { type: result.mime }));
    }
    if (fault === "source") player.src = "blob:unrelated";
    if (fault === "over width") player.videoWidth = 801;
    if (fault === "over height") player.videoHeight = 601;
    if (fault === "fractional") player.videoWidth = 480.9;
    if (fault === "zero") player.videoHeight = 0;
    if (fault === "duration") player.duration = 120.01;
    if (fault === "late resize") {
      player.event("loadedmetadata");
      player.videoWidth = 500;
      player.event("resize");
    }
    if (fault !== "not playable") player.readyState = 2;
    if (fault === "timeout") ctx.mock.timers.tick(15_000);
    else if (fault === "cancel") controller.abort();
    else player.event(fault === "error" ? "error" : "loadeddata");
    await rejected;
    assert.ok(player.paused && player.released);
    assert.equal(resolveObjectURL(url), undefined);
    player.event("loadeddata");
    assert.equal(player.src, "");
  });
}

test("a missing or altered local file never reaches the decoder", async () => {
  for (const mismatch of ["empty", "size", "type", "revision", "too large"]) {
    const { inspect, player, store, result, config } = await setup();
    if (mismatch === "empty") await store.delete(result.recording_id);
    if (mismatch === "size") result.size_bytes++;
    if (mismatch === "type") result.mime = "video/mp4";
    if (mismatch === "revision") store.revision = async () => null;
    if (mismatch === "too large") config.maxSizeBytes = 2;
    await assert.rejects(inspect());
    assert.equal(player.src, "");
    assert.equal(player.paused, false);
  }
});

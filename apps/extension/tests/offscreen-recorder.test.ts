import test from "node:test";
import { setImmediate } from "node:timers/promises";
import assert from "node:assert/strict";
import {
  DEFAULT_RECORDING_CONFIG,
  OffscreenRecorder,
  normalizeContainerMime,
  resolveRecordingConfig,
  selectRecorderMime,
  type MediaRecorderLike,
  type MediaStreamLike,
  type MediaStreamTrackLike,
  type RecordingResult,
  type RecordingWarning,
} from "../src/offscreen/recorder-core.ts";
import { createOffscreenHandler } from "../src/offscreen/offscreen.ts";
import { MSG } from "../src/lib/messages.ts";

class FakeTrack implements MediaStreamTrackLike {
  kind = "video";
  stopped = false;
  settings: Record<string, unknown>;
  constructor(settings: Record<string, unknown> = { width: 1280, height: 720, frameRate: 30 }) {
    this.settings = settings;
  }
  stop(): void {
    this.stopped = true;
  }
  getSettings(): Record<string, unknown> {
    return this.settings;
  }
}

class FakeStream implements MediaStreamLike {
  tracks: FakeTrack[];
  constructor(tracks: FakeTrack[] = [new FakeTrack()]) {
    this.tracks = tracks;
  }
  getTracks(): MediaStreamTrackLike[] {
    return this.tracks;
  }
  getVideoTracks(): MediaStreamTrackLike[] {
    return this.tracks;
  }
}

class FakeRecorder implements MediaRecorderLike {
  state = "inactive";
  mimeType: string;
  ondataavailable: ((event: { data: Blob }) => void) | null = null;
  onstop: (() => void) | null = null;
  onerror: ((event: { error?: unknown }) => void) | null = null;
  startedWith: number | undefined;
  stopCalls = 0;
  constructor(_stream: MediaStreamLike, options: { mimeType: string }) {
    this.mimeType = options.mimeType;
  }
  start(timesliceMs?: number): void {
    this.state = "recording";
    this.startedWith = timesliceMs;
  }
  stop(): void {
    this.stopCalls += 1;
    this.state = "inactive";
  }
  emit(data: Blob): void {
    this.ondataavailable?.({ data });
  }
  fireStop(): void {
    this.onstop?.();
  }
  fireError(): void {
    this.onerror?.({ error: new Error("boom") });
  }
}

function setup(options: {
  now?: () => number;
  trackSettings?: Record<string, unknown>;
} = {}) {
  let currentNow = 1_000;
  const clock = options.now;
  const timers: Array<{ id: number; fn: () => void; ms: number; cleared: boolean }> = [];
  let timerId = 0;
  const chunks: Array<{ size: number; type: string }> = [];
  const warnings: RecordingWarning[] = [];
  const states: string[] = [];
  let result: RecordingResult | null = null;
  let error: { code: string; message: string } | null = null;
  let recorder: FakeRecorder | null = null;
  const stream = new FakeStream([new FakeTrack(options.trackSettings)]);
  const offscreen = new OffscreenRecorder({
    nowMs: () => (clock ? clock() : currentNow),
    setTimer: (fn, ms) => {
      const timer = { id: ++timerId, fn, ms, cleared: false };
      timers.push(timer);
      return timer;
    },
    clearTimer: (handle) => {
      (handle as { cleared: boolean }).cleared = true;
    },
    createRecorder: (_stream, opts) => {
      recorder = new FakeRecorder(_stream, opts);
      return recorder;
    },
    isTypeSupported: (mime) => mime === "video/webm;codecs=vp8" || mime === "video/webm",
    onChunk: (chunk) => chunks.push({ size: chunk.size, type: chunk.type }),
    onWarning: (warning) => warnings.push(warning),
    onState: (state) => states.push(state),
    onStop: (value) => {
      result = value;
    },
    onError: (code, message) => {
      error = { code, message };
    },
  });
  return {
    offscreen,
    stream,
    timers,
    chunks,
    warnings,
    states,
    get result() {
      return result;
    },
    get error() {
      return error;
    },
    get recorder() {
      return recorder;
    },
    advance(ms: number) {
      currentNow += ms;
    },
    fireTimer(predicate: (timer: { ms: number; fn: () => void; cleared: boolean }) => boolean): void {
      const timer = timers.find((entry) => !entry.cleared && predicate(entry));
      assert.ok(timer, "expected a pending timer");
      timer!.cleared = true;
      timer!.fn();
    },
  };
}

test("recorder config/mime helpers pick a server allowlisted container and bound values", () => {
  assert.equal(selectRecorderMime((mime) => mime === "video/mp4"), "video/mp4");
  assert.equal(selectRecorderMime((mime) => mime === "video/webm"), "video/webm");
  assert.equal(selectRecorderMime(() => false), "video/webm");
  assert.equal(selectRecorderMime(), "video/webm");
  assert.equal(normalizeContainerMime("video/webm;codecs=vp8"), "video/webm");
  assert.equal(normalizeContainerMime("video/mp4;codecs=avc1"), "video/mp4");
  assert.equal(normalizeContainerMime("something/else"), "video/webm");
  const resolved = resolveRecordingConfig({ maxDurationMs: 50_000, maxSizeBytes: 999, fps: 9999, maxFrameCount: 10_000_000 });
  assert.equal(resolved.maxDurationMs, 50_000);
  assert.equal(resolved.maxSizeBytes, 999);
  assert.equal(resolved.fps, 240);
  assert.equal(resolved.maxFrameCount <= 3_600_000, true);
  assert.equal(DEFAULT_RECORDING_CONFIG.maxDurationMs, 120_000);
});

test("OffscreenRecorder records chunks with bounded metadata and clean stop tracks", () => {
  const h = setup();
  const started = h.offscreen.start({ recordingId: "rec-1", stream: h.stream });
  assert.deepEqual(started, { ok: true });
  assert.equal(h.offscreen.state, "recording");
  assert.equal(h.recorder?.startedWith, 1_000);
  h.recorder!.emit(new Blob(["a".repeat(40)], { type: "video/webm" }));
  h.advance(2_500);
  h.recorder!.emit(new Blob(["b".repeat(60)], { type: "video/webm" }));
  h.offscreen.stop("user");
  h.advance(500);
  h.recorder!.fireStop();
  assert.equal(h.offscreen.state, "stopped");
  assert.ok(h.result);
  assert.equal(h.result!.recording_id, "rec-1");
  assert.equal(h.result!.mime, "video/webm");
  assert.equal(h.result!.size_bytes, 100);
  assert.equal(h.result!.duration_ms, 2_500);
  assert.equal(h.result!.width, 1280);
  assert.equal(h.result!.height, 720);
  assert.equal("fps" in h.result, false);
  assert.equal("frame_count" in h.result, false);
  assert.equal(h.result!.chunks, 2);
  assert.equal(h.result!.stop_reason, "user");
  assert.equal(h.stream.tracks[0]!.stopped, true);
  assert.deepEqual(h.chunks.map((chunk) => chunk.size), [40, 60]);
  assert.equal(h.offscreen.bytes, 100);
  assert.equal(h.offscreen.blob().size, 100);
});

test("OffscreenRecorder rejects oversized resolution before starting and stops the stream", () => {
  const h = setup({ trackSettings: { width: 3840, height: 2160, frameRate: 30 } });
  const started = h.offscreen.start({ recordingId: "rec-hi", stream: h.stream });
  assert.equal(started.ok, false);
  if (!started.ok) assert.equal(started.code, "recording_resolution_exceeded");
  assert.equal(h.offscreen.state, "error");
  assert.equal(h.error?.code, "recording_resolution_exceeded");
  assert.equal(h.stream.tracks[0]!.stopped, true);
  assert.equal(h.recorder, null);
});

test("OffscreenRecorder enforces duration/frame cap warnings and automatic stop", () => {
  const h = setup({ trackSettings: { width: 1280, height: 720, frameRate: 30 } });
  const started = h.offscreen.start({
    recordingId: "rec-cap",
    stream: h.stream,
    config: { maxDurationMs: 1_000, fps: 30, warnAtRatio: 0.5 },
  });
  assert.deepEqual(started, { ok: true });
  assert.equal(h.timers.some((timer) => timer.ms === 500), true);
  assert.equal(h.timers.some((timer) => timer.ms === 990), true);
  h.advance(500);
  h.fireTimer((timer) => timer.ms === 500);
  h.recorder!.emit(new Blob(["video"]));
  assert.equal(h.warnings.some((warning) => warning.code === "duration_warning"), true);
  h.advance(500);
  h.fireTimer((timer) => timer.ms === 990);
  assert.equal(h.offscreen.state, "stopping");
  assert.equal(h.recorder?.stopCalls, 1);
  assert.equal(h.warnings.some((warning) => warning.code === "cap_reached"), true);
  h.recorder!.fireStop();
  assert.ok(h.result);
  assert.equal(h.result!.stop_reason, "duration_cap");
  assert.equal(h.result!.duration_ms, 1_000);

  // Frame cap shortens the effective duration timer (30 frames at 30 fps = 1000 ms).
  const h2 = setup({ trackSettings: { width: 800, height: 600, frameRate: 1 } });
  h2.offscreen.start({
    recordingId: "rec-frames",
    stream: h2.stream,
    config: { maxDurationMs: 10_000, fps: 30, maxFrameCount: 30 },
  });
  assert.equal(h2.timers.some((timer) => timer.ms === 990), true);
});

// A byte prefix (formerly expected as a successful 100-byte result) can split a
// container element and omit the trailer. Only a complete recording is usable.
test("OffscreenRecorder discards the entire recording on byte overflow", () => {
  const h = setup();
  h.offscreen.start({
    recordingId: "rec-size",
    stream: h.stream,
    config: { maxSizeBytes: 100, maxDurationMs: 10_000, fps: 30, warnAtRatio: 0.8 },
  });
  h.recorder!.emit(new Blob(["a".repeat(80)], { type: "video/webm" }));
  assert.equal(h.warnings.some((warning) => warning.code === "size_warning"), true);
  h.recorder!.emit(new Blob(["b".repeat(50)], { type: "video/webm" }));
  assert.equal(h.offscreen.state, "error");
  assert.equal(h.recorder?.stopCalls, 1);
  assert.equal(h.warnings.some((warning) => warning.code === "cap_reached"), true);
  assert.equal(h.offscreen.bytes, 0);
  h.recorder!.emit(new Blob(["c".repeat(100)], { type: "video/webm" }));
  assert.deepEqual(h.chunks.map(chunk => chunk.size), [80]);
  h.recorder!.fireStop();
  assert.equal(h.result, null);
  assert.equal(h.offscreen.blob().size, 0);
  assert.ok(h.error);
});

test("requires exactly one video track with readable positive integer dimensions", () => {
  for (const tracks of [
    [], [new FakeTrack(), new FakeTrack()], [new FakeTrack(), Object.assign(new FakeTrack(), { kind: "audio" })],
    [Object.assign(new FakeTrack(), { kind: "" })],
    [Object.assign(new FakeTrack(), { getSettings: undefined })],
    [Object.assign(new FakeTrack(), { getSettings() { throw new Error(); } })],
    ...[undefined, 0, -1, 1.5, NaN, Infinity, "800"].map(width => [new FakeTrack({ width, height: 600 })]),
    [new FakeTrack({ width: 800 })],
  ]) {
    const h = setup();
    h.stream.tracks = tracks;
    assert.equal(h.offscreen.start({ recordingId: "invalid", stream: h.stream }).ok, false);
    assert.ok(tracks.every(track => track.stopped));
    assert.ok(h.error);
    assert.equal(h.recorder, null);
  }
});

test("checks live geometry at every chunk and before stop, even without a new chunk", () => {
  for (const action of ["chunk", "stop"]) {
    for (const height of [1081, 0, 5.5]) {
      const h = setup();
      h.offscreen.start({ recordingId: "resize", stream: h.stream });
      h.recorder!.emit(new Blob(["first"]));
      h.stream.tracks[0]!.settings.height = height;
      if (action === "chunk") h.recorder!.emit(new Blob(["bad"]));
      else h.offscreen.stop();
      assert.equal(h.offscreen.state, "error");
      assert.equal(h.stream.tracks[0]!.stopped, true);
      h.recorder!.fireStop();
      assert.equal(h.result, null);
      assert.equal(h.chunks.length, 1);
      assert.equal(h.offscreen.bytes, 0);
    }
  }
});

test("tabCapture can settle within bounds; release tracks immediately, accept final bytes", () => {
  const h = setup();
  h.offscreen.start({ recordingId: "settle", stream: h.stream });
  const track = h.stream.tracks[0]!;
  track.settings = { width: 960, height: 540 };
  h.recorder!.emit(new Blob(["a"]));
  track.settings = { width: 800, height: 600 };
  h.advance(400);
  h.offscreen.stop();
  assert.equal(track.stopped, true);
  track.settings = {};
  h.advance(500);
  h.recorder!.emit(new Blob(["b"]));
  h.recorder!.fireStop();
  assert.equal(h.result?.width, 800);
  assert.equal(h.result?.height, 600);
  assert.equal(h.result?.duration_ms, 400);
  assert.equal(h.result?.size_bytes, 2);
});

test("a track still live after stop cannot enter final delivery", () => {
  const h = setup();
  Object.assign(h.stream.tracks[0]!, { readyState: "live" });
  h.offscreen.start({ recordingId: "still-live", stream: h.stream });
  h.recorder!.emit(new Blob(["abc"]));
  h.advance(500);
  h.offscreen.stop();
  h.recorder!.fireStop();
  assert.equal(h.offscreen.state, "error");
  assert.equal(h.result, null);
});

test("default warning and automatic stop measure capture only, excluding delayed stop event", () => {
  const h = setup();
  h.offscreen.start({ recordingId: "default", stream: h.stream });
  h.advance(96_000);
  h.fireTimer(t => t.ms === 96_000);
  assert.equal(h.warnings[0]?.code, "duration_warning");
  h.advance(23_907); // Timer delivery 7 ms late, still within the hard cap.
  h.fireTimer(t => t.ms === 119_900);
  assert.equal(h.stream.tracks[0]!.stopped, true);
  h.advance(500);
  h.recorder!.emit(new Blob(["final"]));
  h.recorder!.fireStop();
  assert.equal(h.result?.duration_ms, 119_907);
  assert.equal(h.result?.truncated, false);
});

for (const failure of ["throw", "stop then throw", "timeout", "final overflow", "late stop", "late chunk", "unexpected stop", "empty", "zero duration"]) {
  test(`no result or retained prefix after ${failure}`, () => {
    const h = setup();
    h.offscreen.start({ recordingId: "bad", stream: h.stream, config: { maxSizeBytes: 4 } });
    if (failure !== "empty") h.recorder!.emit(new Blob(["abc"]));
    if (failure !== "zero duration") h.advance(failure.startsWith("late") ? 120_001 : 500);
    if (failure === "throw") h.recorder!.stop = () => { throw new Error(); };
    if (failure === "stop then throw") h.recorder!.stop = () => {
      h.recorder!.fireStop();
      throw new Error();
    };
    if (failure === "late chunk") h.recorder!.emit(new Blob(["d"]));
    else if (failure !== "unexpected stop") h.offscreen.stop();
    if (failure === "timeout") h.fireTimer(t => t.ms > 0 && t.ms <= 10_000);
    if (failure === "final overflow") h.recorder!.emit(new Blob(["de"]));
    h.recorder!.fireStop();
    assert.equal(h.result, null);
    assert.ok(h.error);
    assert.equal(h.offscreen.bytes, 0);
    assert.equal(h.stream.tracks[0]!.stopped, true);
    assert.ok(h.timers.every(t => t.cleared));
  });
}

test("queued callbacks and timers cannot affect a restarted recorder", () => {
  const h = setup();
  h.offscreen.start({ recordingId: "old", stream: h.stream });
  const { ondataavailable, onstop, onerror } = h.recorder!;
  h.offscreen.stop();
  const timers = [...h.timers];
  h.offscreen.cancel();
  h.offscreen.start({ recordingId: "new", stream: new FakeStream() });
  ondataavailable!({ data: new Blob(["old"]) });
  onstop!();
  onerror!({});
  timers.forEach(t => t.fn());
  assert.equal(h.offscreen.state, "recording");
  assert.equal(h.offscreen.bytes, 0);
  assert.equal(h.warnings.length, 0);
  assert.equal(h.error, null);
  const beforeStop = h.result;
  assert.equal(beforeStop, null);
  h.advance(500);
  h.offscreen.stop();
  timers.forEach(t => t.fn());
  h.recorder!.emit(new Blob(["new"]));
  h.recorder!.fireStop();
  assert.equal(h.result?.recording_id, "new");
});

test("OffscreenRecorder cancel discards chunks, stops tracks and never emits a result", () => {
  const h = setup();
  h.offscreen.start({ recordingId: "rec-cancel", stream: h.stream });
  h.recorder!.emit(new Blob(["x".repeat(30)], { type: "video/webm" }));
  assert.equal(h.chunks.length, 1);
  h.offscreen.cancel();
  h.recorder!.fireStop();
  assert.equal(h.offscreen.state, "cancelled");
  assert.equal(h.result, null);
  assert.equal(h.offscreen.bytes, 0);
  assert.equal(h.stream.tracks[0]!.stopped, true);
  assert.equal(h.recorder?.stopCalls, 1);
});

function videoAck(state: "recording" | "processing" | "ready") {
  return { ok: true, status: { state, kind: "video", recording_id: "rec-off",
    draft_id: state === "ready" ? "rec-off" : null, error: null } };
}

for (const [event, code] of [
  [MSG.recordingChunk, "recording_chunk_failed"],
  [MSG.recordingStateEvent, "recording_stop_failed"],
  [MSG.recordingCompleteEvent, "recording_finalize_failed"],
] as const) {
  const complete = event === MSG.recordingCompleteEvent;
  const good = videoAck(complete ? "ready" : "processing");
  for (const [name, reply] of Object.entries({
    missing: undefined, empty: {}, negative: { ...good, ok: false }, noOk: { status: good.status },
    noStatus: { ok: true }, noState: { ok: true, status: { ...good.status, state: undefined } },
    wrongSession: { ok: true, status: { ...good.status, recording_id: "other" } },
    trace: { ok: true, status: { ...good.status, kind: "trace" } },
    error: { ok: true, status: { ...good.status, state: "error" } },
    workerError: { ok: true, status: { ...good.status, error: { code: "failed", message: "failed" } } },
    wrongPhase: videoAck(event === MSG.recordingChunk ? "ready" : "recording"),
    ...(complete ? { wrongDraft: { ok: true, status: { ...good.status, draft_id: "other" } } } : {}),
  })) {
    test(`offscreen rejects ${name} ACK for ${event}`, async () => {
      const sent: Array<{ type: string; code?: string; seq?: number }> = [];
      let inspections = 0;
      let now = 100;
      let recorder!: FakeRecorder;
      const handler = createOffscreenHandler({
        addListener() {},
        async sendMessage(message) {
          const raw = message as typeof sent[number];
          sent.push(raw);
          if (raw.type === event && (event !== MSG.recordingChunk || raw.seq === 2)) return reply;
          return videoAck(raw.type === MSG.recordingCompleteEvent ? "ready" : "processing");
        },
      }, {
        getUserMedia: async () => new FakeStream(), nowMs: () => now, setTimer: () => 0,
        createRecorder: (stream, opts) => recorder = new FakeRecorder(stream, opts),
        inspectRecording: async result => {
          inspections++;
          return { width: result.width, height: result.height, playback_ms: null,
            media_revision: "018f4030-5234-7908-8934-0123456789ab" };
        },
      });
      handler.handleMessage({ type: MSG.offscreenRecordingStart, recordingId: "rec-off", streamId: "s" });
      await setImmediate();
      now += 500;
      assert.ok(handler.handleMessage({ type: MSG.offscreenRecordingStop }).ok);
      for (const part of ["first", "second", "last"]) recorder.emit(new Blob([part]));
      recorder.fireStop();
      await setImmediate();
      assert.equal(inspections, complete ? 1 : 0);
      assert.equal(sent.filter(m => m.type === MSG.recordingCompleteEvent).length, complete ? 1 : 0);
      assert.deepEqual(sent.filter(m => m.type === MSG.recordingErrorEvent).map(m => m.code), [code]);
      if (event === MSG.recordingChunk) {
        assert.deepEqual(sent.filter(m => m.type === event).map(m => m.seq), [1, 2]);
      }
      assert.equal(handler.handleMessage({ type: MSG.offscreenRecordingCancel }).ok, false);
    });
  }
}

test("offscreen message handler starts via tab getUserMedia, forwards chunks and rejects malformed messages", async () => {
  const sent: unknown[] = [];
  let listener:
    | ((
        message: unknown,
        sender: unknown,
        sendResponse: (response: unknown) => void,
      ) => boolean | void)
    | null = null;
  const runtime = {
    sendMessage: (message: unknown) => {
      sent.push(message);
      const type = (message as { type: string }).type;
      return Promise.resolve(videoAck(type === MSG.recordingChunk ? "recording" :
        type === MSG.recordingStateEvent ? "processing" : "ready"));
    },
    addListener: (fn: typeof listener) => {
      listener = fn;
    },
  };
  const stream: FakeStream = new FakeStream();
  let now = 5_000;
  const holder: { recorder: FakeRecorder | null; constraints?: MediaStreamConstraints } = { recorder: null };
  const handler = createOffscreenHandler(runtime, {
    inspectRecording: async result => ({
      width: result.width, height: result.height, media_revision: "018f4030-5234-7908-8934-0123456789ab",
      playback_ms: null,
    }),
    getUserMedia: async constraints => {
      holder.constraints = constraints;
      return stream;
    },
    createRecorder: (_s, opts) => {
      const recorder = new FakeRecorder(_s, opts);
      holder.recorder = recorder;
      return recorder;
    },
    isTypeSupported: () => true,
    nowMs: () => now,
  });
  assert.ok(listener);
  assert.equal(handler.handleMessage({ type: MSG.offscreenRecordingStart }).ok, false);
  assert.equal(
    handler.handleMessage({
      type: MSG.offscreenRecordingStart,
      recordingId: "nope",
      streamId: "",
    }).error,
    "malformed_request",
  );
  assert.equal(
    handler.handleMessage({
      type: MSG.offscreenRecordingStart,
      recordingId: "rec-off",
      streamId: "stream-id",
    }).ok,
    true,
  );
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.ok(holder.recorder);
  // Chromium rejects a mix of standard constraints and mandatory chromeMediaSource.
  assert.deepEqual(holder.constraints, {
    audio: false,
    video: { mandatory: {
      chromeMediaSource: "tab", chromeMediaSourceId: "stream-id",
      maxWidth: 1920, maxHeight: 1080, maxFrameRate: 30,
    } },
  });
  holder.recorder!.emit(new Blob(["abc"], { type: "video/webm" }));
  await new Promise((resolve) => setTimeout(resolve, 5));
  assert.equal(
    sent.some(
      (message) =>
        typeof message === "object" &&
        message !== null &&
        (message as { type?: string; recordingId?: string }).type === MSG.recordingChunk &&
        (message as { recordingId?: string }).recordingId === "rec-off",
    ),
    true,
  );
  now += 500;
  assert.equal(handler.handleMessage({ type: MSG.offscreenRecordingStop }).ok, true);
  holder.recorder!.fireStop();
  await new Promise((resolve) => setTimeout(resolve, 5));
  assert.equal(
    sent.some(
      (message) =>
        typeof message === "object" &&
        message !== null &&
        (message as { type?: string }).type === MSG.recordingCompleteEvent,
    ),
    true,
  );
  assert.equal(handler.handleMessage({ type: MSG.offscreenRecordingCancel }).ok, false);
  assert.equal(sent.some(m => (m as { type: string }).type === MSG.recordingErrorEvent), false);
});

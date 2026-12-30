import test from "node:test";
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
  h.recorder!.fireStop();
  h.offscreen.stop("user");
  h.recorder!.fireStop();
  assert.equal(h.offscreen.state, "stopped");
  assert.ok(h.result);
  assert.equal(h.result!.recording_id, "rec-1");
  assert.equal(h.result!.mime, "video/webm");
  assert.equal(h.result!.size_bytes, 100);
  assert.equal(h.result!.duration_ms, 2_500);
  assert.equal(h.result!.width, 1280);
  assert.equal(h.result!.height, 720);
  assert.equal(h.result!.fps, 30);
  assert.equal(h.result!.frame_count, 75);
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
  assert.equal(h.timers.some((timer) => timer.ms === 1_000), true);
  h.advance(500);
  h.fireTimer((timer) => timer.ms === 500);
  assert.equal(h.warnings.some((warning) => warning.code === "duration_warning"), true);
  h.advance(500);
  h.fireTimer((timer) => timer.ms === 1_000);
  assert.equal(h.offscreen.state, "stopping");
  assert.equal(h.recorder?.stopCalls, 1);
  assert.equal(h.warnings.some((warning) => warning.code === "cap_reached"), true);
  h.recorder!.fireStop();
  assert.ok(h.result);
  assert.equal(h.result!.stop_reason, "duration_cap");
  assert.equal(h.result!.duration_ms, 1_000);

  // Frame cap shortens the effective duration timer (30 frames at 30 fps = 1000 ms).
  const h2 = setup();
  h2.offscreen.start({
    recordingId: "rec-frames",
    stream: h2.stream,
    config: { maxDurationMs: 10_000, fps: 30, maxFrameCount: 30 },
  });
  assert.equal(h2.timers.some((timer) => timer.ms === 1_000), true);
});

test("OffscreenRecorder truncates at the size cap with an early-stop warning", () => {
  const h = setup();
  h.offscreen.start({
    recordingId: "rec-size",
    stream: h.stream,
    config: { maxSizeBytes: 100, maxDurationMs: 10_000, fps: 30, warnAtRatio: 0.8 },
  });
  h.recorder!.emit(new Blob(["a".repeat(80)], { type: "video/webm" }));
  assert.equal(h.warnings.some((warning) => warning.code === "size_warning"), true);
  h.recorder!.emit(new Blob(["b".repeat(50)], { type: "video/webm" }));
  assert.equal(h.offscreen.state, "stopping");
  assert.equal(h.recorder?.stopCalls, 1);
  assert.equal(h.warnings.some((warning) => warning.code === "cap_reached"), true);
  assert.equal(h.offscreen.bytes, 100);
  h.recorder!.emit(new Blob(["c".repeat(100)], { type: "video/webm" }));
  assert.equal(h.offscreen.bytes, 100, "overflow chunk dropped while stopping");
  h.recorder!.fireStop();
  assert.ok(h.result);
  assert.equal(h.result!.size_bytes, 100);
  assert.equal(h.result!.truncated, true);
  assert.equal(h.result!.stop_reason, "size_cap");
  assert.equal(h.offscreen.blob().size, 100);
});

test("OffscreenRecorder cancel discards chunks, stops tracks and never emits a result", () => {
  const h = setup();
  h.offscreen.start({ recordingId: "rec-cancel", stream: h.stream });
  h.recorder!.emit(new Blob(["x".repeat(30)], { type: "video/webm" }));
  assert.equal(h.chunks.length, 1);
  h.recorder!.fireStop();
  h.offscreen.cancel();
  // start again then cancel while recording
  const h2 = setup();
  h2.offscreen.start({ recordingId: "rec-cancel2", stream: h2.stream });
  h2.recorder!.emit(new Blob(["y".repeat(25)], { type: "video/webm" }));
  h2.recorder!.fireStop();
  const h3 = setup();
  h3.offscreen.start({ recordingId: "rec-cancel3", stream: h3.stream });
  h3.recorder!.emit(new Blob(["z".repeat(25)], { type: "video/webm" }));
  h3.offscreen.cancel();
  h3.recorder!.fireStop();
  assert.equal(h3.offscreen.state, "cancelled");
  assert.equal(h3.result, null);
  assert.equal(h3.offscreen.bytes, 0);
  assert.equal(h3.stream.tracks[0]!.stopped, true);
  assert.equal(h3.recorder?.stopCalls, 1);
});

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
      return Promise.resolve();
    },
    addListener: (fn: typeof listener) => {
      listener = fn;
    },
  };
  const stream: FakeStream = new FakeStream();
  const holder: { recorder: FakeRecorder | null; constraints?: MediaStreamConstraints } = { recorder: null };
  const handler = createOffscreenHandler(runtime, {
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
    nowMs: () => 5_000,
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
});

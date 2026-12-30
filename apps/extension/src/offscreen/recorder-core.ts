/**
 * Bounded MediaRecorder pipeline core for tab recording (P5-04).
 *
 * The offscreen document owns the tab media stream and the MediaRecorder; this DOM-free core
 * enforces explicit start/stop/cancel, duration/size/resolution caps, chunked delivery
 * and early-stop warnings. Tests inject a fake MediaRecorder, stream and clock.
 */
import {
  MAX_VIDEO_BYTES,
  MAX_VIDEO_DIMENSION,
  MAX_VIDEO_DURATION_MS,
  MAX_VIDEO_FPS,
  MAX_VIDEO_FRAME_COUNT,
  type RecordingMime,
} from "../lib/recording-drafts.ts";

export const RECORDING_PROBE = "atrium.offscreen.recording.probe";
export const TRANSFER_BYTES = 1024 * 1024;

export interface RecordingConfig {
  /** Hard client-side recording duration cap (default 120 s). */
  maxDurationMs: number;
  /** Hard client-side byte cap (default 500 MiB, matching the server video cap). */
  maxSizeBytes: number;
  /** Maximum video width in pixels (default 1920). */
  maxWidth: number;
  /** Maximum video height in pixels (default 1080). */
  maxHeight: number;
  /** Target/recording frame rate cap (default 30). */
  fps: number;
  /** Duration budget at configured fps; MediaRecorder does not report encoded frame counts. */
  maxFrameCount: number;
  /** MediaRecorder timeslice for chunked delivery (default 1000 ms). */
  timesliceMs: number;
  /** Emit a warning at this fraction of duration/size cap (default 0.8). */
  warnAtRatio: number;
}

export const DEFAULT_RECORDING_CONFIG: Readonly<RecordingConfig> = Object.freeze({
  maxDurationMs: 120_000,
  maxSizeBytes: MAX_VIDEO_BYTES,
  maxWidth: 1920,
  maxHeight: 1080,
  fps: 30,
  maxFrameCount: 3_600,
  timesliceMs: 1_000,
  warnAtRatio: 0.8,
});

export type StopReason =
  | "user"
  | "duration_cap"
  | "size_cap"
  | "frame_cap"
  | "resolution_cap"
  | "error";

export type RecordingWarningCode = "duration_warning" | "size_warning" | "cap_reached";

export interface RecordingWarning {
  code: RecordingWarningCode;
  detail: string;
}

export interface RecordingResult {
  recording_id: string;
  mime: RecordingMime;
  recorder_mime: string;
  size_bytes: number;
  width: number;
  height: number;
  duration_ms: number;
  chunks: number;
  stop_reason: StopReason;
  truncated: boolean;
  warnings: RecordingWarning[];
}

export type RecorderState = "idle" | "recording" | "stopping" | "stopped" | "cancelled" | "error";

export interface MediaStreamTrackLike {
  kind?: string;
  readyState?: string;
  stop(): void;
  getSettings?(): Record<string, unknown>;
}

export interface MediaStreamLike {
  getTracks(): MediaStreamTrackLike[];
  getVideoTracks?(): MediaStreamTrackLike[];
}

export interface MediaRecorderLike {
  state?: string;
  mimeType?: string;
  ondataavailable: ((event: { data: Blob }) => void) | null;
  onstop: (() => void) | null;
  onerror: ((event: { error?: unknown }) => void) | null;
  start(timesliceMs?: number): void;
  stop(): void;
}

export interface RecorderDeps {
  createRecorder?: (stream: MediaStreamLike, options: { mimeType: string }) => MediaRecorderLike;
  selectMime?: (isTypeSupported?: (mime: string) => boolean) => string;
  nowMs?: () => number;
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (handle: unknown) => void;
  streamOnly?: boolean;
  onChunk?: (chunk: Blob, cumulativeBytes: number) => void;
  onWarning?: (warning: RecordingWarning) => void;
  onState?: (state: RecorderState) => void;
  onStop?: (result: RecordingResult) => void;
  onError?: (code: string, message: string) => void;
  isTypeSupported?: (mime: string) => boolean;
}

export interface RecorderStartInput {
  recordingId: string;
  stream: MediaStreamLike;
  config?: Partial<RecordingConfig>;
}

const MIME_CANDIDATES = [
  "video/webm;codecs=vp8",
  "video/webm;codecs=vp9",
  "video/webm",
  "video/mp4",
] as const;

export function selectRecorderMime(
  isTypeSupported?: (mime: string) => boolean,
): string {
  if (typeof isTypeSupported === "function") {
    for (const candidate of MIME_CANDIDATES) {
      try {
        if (isTypeSupported(candidate)) return candidate;
      } catch {
        // ignore unsupported probe
      }
    }
  }
  return "video/webm";
}

export function normalizeContainerMime(mime: string): RecordingMime {
  return /^video\/mp4/i.test(mime) ? "video/mp4" : "video/webm";
}

export function resolveRecordingConfig(input: Partial<RecordingConfig> = {}): RecordingConfig {
  const merged = { ...DEFAULT_RECORDING_CONFIG, ...input };
  const numberOr = (value: unknown, fallback: number, min: number, max: number): number => {
    if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
    return Math.min(max, Math.max(min, value));
  };
  const maxDurationMs = Math.round(numberOr(merged.maxDurationMs, DEFAULT_RECORDING_CONFIG.maxDurationMs, 1, MAX_VIDEO_DURATION_MS));
  const fps = numberOr(merged.fps, DEFAULT_RECORDING_CONFIG.fps, 1, MAX_VIDEO_FPS);
  const maxFrameCount = Math.round(
    numberOr(
      merged.maxFrameCount,
      Math.min(MAX_VIDEO_FRAME_COUNT, Math.max(1, Math.round((maxDurationMs / 1000) * fps))),
      1,
      MAX_VIDEO_FRAME_COUNT,
    ),
  );
  return {
    maxDurationMs,
    maxSizeBytes: Math.round(numberOr(merged.maxSizeBytes, DEFAULT_RECORDING_CONFIG.maxSizeBytes, 1, MAX_VIDEO_BYTES)),
    maxWidth: Math.round(numberOr(merged.maxWidth, DEFAULT_RECORDING_CONFIG.maxWidth, 1, MAX_VIDEO_DIMENSION)),
    maxHeight: Math.round(numberOr(merged.maxHeight, DEFAULT_RECORDING_CONFIG.maxHeight, 1, MAX_VIDEO_DIMENSION)),
    fps,
    maxFrameCount,
    timesliceMs: Math.round(numberOr(merged.timesliceMs, DEFAULT_RECORDING_CONFIG.timesliceMs, 50, 10_000)),
    warnAtRatio: numberOr(merged.warnAtRatio, DEFAULT_RECORDING_CONFIG.warnAtRatio, 0.1, 0.99),
  };
}

const STOP_TIMEOUT_MS = 5_000;

export class OffscreenRecorder {
  readonly #deps: RecorderDeps;
  #state: RecorderState = "idle";
  #recordingId: string | null = null;
  #config: RecordingConfig = resolveRecordingConfig();
  #stream: MediaStreamLike | null = null;
  #recorder: MediaRecorderLike | null = null;
  #startedAt = 0;
  #durationMs = 0;
  #stopTimer: unknown = null;
  #stopEventReceived = false;
  #blobParts: Blob[] = [];
  #bytes = 0;
  #chunkCount = 0;
  #durationTimer: unknown = null;
  #warningTimer: unknown = null;
  #warnings: RecordingWarning[] = [];
  #stopReason: StopReason = "user";
  #dimensions: { width: number; height: number } | null = null;
  #video: MediaStreamTrackLike | null = null;
  #recorderMime = "video/webm";
  #durationWarningSent = false;
  #sizeWarningSent = false;

  constructor(deps: RecorderDeps = {}) {
    this.#deps = deps;
  }

  get state(): RecorderState {
    return this.#state;
  }

  get captureStopped(): boolean {
    return this.#state === "stopped" || (this.#state === "stopping" && this.#stream === null);
  }

  #now(): number {
    return this.#deps.nowMs?.() ?? performance.now();
  }

  #setTimer(fn: () => void, ms: number): unknown {
    return (this.#deps.setTimer ?? ((callback, delay) => setTimeout(callback, delay)))(fn, ms);
  }

  #clearTimer(handle: unknown): void {
    if (handle === null || handle === undefined) return;
    (this.#deps.clearTimer ?? ((value) => clearTimeout(value as ReturnType<typeof setTimeout>)))(handle);
  }

  #setState(state: RecorderState): void {
    this.#state = state;
    this.#deps.onState?.(state);
  }

  #warn(code: RecordingWarningCode, detail: string): void {
    const warning: RecordingWarning = { code, detail };
    this.#warnings.push(warning);
    this.#deps.onWarning?.(warning);
  }

  #checkGeometry() {
    try {
      const tracks = this.#stream!.getTracks();
      const video = tracks[0];
      if (tracks.length !== 1 || video?.kind !== "video" || video.readyState === "ended" ||
          (this.#video && video !== this.#video)) {
        return this.#fail("recording_invalid_stream", "Recording requires exactly one live video track.");
      }
      this.#video = video;
      const { width, height } = video.getSettings?.() ?? {};
      if (typeof width === "number" && Number.isInteger(width) && width > 0 &&
          typeof height === "number" && Number.isInteger(height) && height > 0) {
        if (width > this.#config.maxWidth || height > this.#config.maxHeight) {
          return this.#fail("recording_resolution_exceeded", "Tab resolution exceeds the configured recording cap.");
        }
        // Chromium may initially report nominal tab bounds. Keep the latest live
        // observation for the offscreen document to verify against encoded media.
        this.#dimensions = { width, height };
        return null;
      }
    } catch {
      // Settings may be unavailable when the source disappears.
    }
    return this.#fail("recording_invalid_resolution", "Could not read valid video dimensions.");
  }

  #stopTracks(): boolean {
    const tracks = new Set<MediaStreamTrackLike>();
    let released = true;
    if (this.#video) tracks.add(this.#video);
    try {
      for (const track of this.#stream?.getTracks() ?? []) tracks.add(track);
    } catch {
      // Still release the original track if the stream changed or disappeared.
      released = false;
    }
    for (const track of tracks) {
      try {
        track.stop();
        if (track.readyState !== undefined && track.readyState !== "ended") released = false;
      } catch {
        released = false;
      }
    }
    this.#stream = null;
    this.#video = null;
    return released;
  }

  #clearTimers(): void {
    this.#clearTimer(this.#stopTimer);
    this.#stopTimer = null;
    this.#clearTimer(this.#durationTimer);
    this.#clearTimer(this.#warningTimer);
    this.#durationTimer = null;
    this.#warningTimer = null;
  }

  start(input: RecorderStartInput): { ok: true } | { ok: false; code: string; message: string } {
    if (this.#state === "recording" || this.#state === "stopping") {
      return { ok: false, code: "already_recording", message: "A recording is already in progress." };
    }
    const config = resolveRecordingConfig(input.config);
    const effectiveMaxDuration = Math.min(
      config.maxDurationMs,
      Math.floor(config.maxFrameCount * 1000 / config.fps),
    );
    this.#config = { ...config, maxDurationMs: effectiveMaxDuration };
    this.#stream = input.stream;
    const invalid = this.#checkGeometry();
    if (invalid) return invalid;
    const mime = this.#deps.selectMime?.(this.#deps.isTypeSupported) ?? selectRecorderMime(this.#deps.isTypeSupported);
    const createRecorder =
      this.#deps.createRecorder ??
      ((stream: MediaStreamLike, options: { mimeType: string }) => {
        const Ctor = (globalThis as unknown as {
          MediaRecorder?: new (s: MediaStreamLike, o: { mimeType: string }) => MediaRecorderLike;
        }).MediaRecorder;
        if (!Ctor) throw new Error("MediaRecorder is unavailable.");
        return new Ctor(stream, options);
      });
    let recorder: MediaRecorderLike;
    try {
      recorder = createRecorder(input.stream, { mimeType: mime });
    } catch {
      return this.#fail("recording_unavailable", "MediaRecorder could not start for this tab.");
    }
    this.#recordingId = input.recordingId;
    this.#recorder = recorder;
    this.#recorderMime = recorder.mimeType || mime;
    this.#durationMs = 0;
    this.#stopEventReceived = false;
    this.#blobParts = [];
    this.#bytes = 0;
    this.#chunkCount = 0;
    this.#warnings = [];
    this.#stopReason = "user";
    this.#durationWarningSent = false;
    this.#sizeWarningSent = false;
    recorder.ondataavailable = (event) => {
      if (this.#recorder === recorder) this.#onData(event.data);
    };
    recorder.onerror = () => {
      if (this.#recorder === recorder) this.#fail("recording_failed", "The browser recorder failed.");
    };
    recorder.onstop = () => {
      if (this.#recorder !== recorder) return;
      // Even a synchronous event cannot commit before stop() returns successfully.
      this.#stopEventReceived = true;
      if (this.#state !== "stopping" || !this.#stream) this.#finalize();
    };
    try {
      this.#startedAt = this.#now();
      recorder.start(config.timesliceMs);
    } catch {
      return this.#fail("recording_unavailable", "MediaRecorder could not start for this tab.");
    }
    this.#setState("recording");
    const warningDelay = Math.max(1, Math.round(effectiveMaxDuration * config.warnAtRatio));
    this.#warningTimer = this.#setTimer(() => {
      if (this.#recorder !== recorder || this.#state !== "recording") return;
      if (!this.#durationWarningSent) {
        this.#durationWarningSent = true;
        this.#warn("duration_warning", "Recording is approaching the duration cap.");
      }
    }, warningDelay);
    // Leave room for normal timer jitter without ever clamping actual elapsed time.
    const margin = Math.min(100, Math.floor(effectiveMaxDuration / 100));
    this.#durationTimer = this.#setTimer(() => {
      if (this.#recorder !== recorder || this.#state !== "recording") return;
      this.#warn("cap_reached", "Duration cap reached; stopping recording.");
      this.stop("duration_cap");
    }, Math.max(0, effectiveMaxDuration - margin - (this.#now() - this.#startedAt)));
    return { ok: true };
  }

  #checkElapsed(): boolean {
    const elapsed = this.#now() - this.#startedAt;
    if (!Number.isFinite(elapsed) || elapsed < 0 || elapsed > this.#config.maxDurationMs) {
      this.#fail("recording_invalid_duration", "Recording duration is invalid or exceeds the configured cap.");
      return false;
    }
    this.#durationMs = Math.round(elapsed);
    return true;
  }

  #onData(data: Blob | null | undefined): void {
    if (this.#state !== "recording" && this.#state !== "stopping") return;
    // The final flush is delivered after track release. Its bytes count, but
    // elapsed time and live geometry are frozen at the stop request.
    if (this.#state === "recording" && (this.#checkGeometry() || !this.#checkElapsed())) return;
    if (!data || data.size === 0) return;
    const remaining = this.#config.maxSizeBytes - this.#bytes;
    if (data.size > remaining) {
      this.#warn("cap_reached", "Size cap exceeded; discarding recording.");
      this.#fail("recording_size_exceeded", "Recording exceeds the configured size cap.");
      return;
    }
    this.#appendPart(data);
    if (!this.#sizeWarningSent && this.#bytes >= this.#config.maxSizeBytes * this.#config.warnAtRatio) {
      this.#sizeWarningSent = true;
      this.#warn("size_warning", "Recording is approaching the size cap.");
    }
  }

  #appendPart(part: Blob): void {
    if (!this.#deps.streamOnly) this.#blobParts.push(part);
    this.#bytes += part.size;
    this.#chunkCount += 1;
    this.#deps.onChunk?.(part.type ? part : part.slice(0, part.size, this.#recorderMime), this.#bytes);
  }

  #fail(code: string, message: string): { ok: false; code: string; message: string } {
    this.#discard();
    this.#setState("error");
    this.#deps.onError?.(code, message);
    return { ok: false, code, message };
  }

  stop(reason: StopReason = "user"): void {
    const recorder = this.#recorder;
    if (!recorder || this.#state !== "recording" || this.#checkGeometry() || !this.#checkElapsed()) return;
    this.#stopReason = reason;
    this.#clearTimers();
    this.#setState("stopping");
    try {
      recorder.stop();
    } catch {
      if (this.#recorder === recorder) this.#fail("recording_stop_failed", "The browser recorder could not stop.");
      return;
    }
    if (this.#recorder !== recorder) return;
    if (!this.#stopTracks()) {
      this.#fail("recording_stop_failed", "The capture track could not be released.");
      return;
    }
    if (this.#stopEventReceived) return this.#finalize();
    this.#stopTimer = this.#setTimer(() => {
      if (this.#recorder === recorder) this.#fail("recording_stop_timeout", "The browser recorder did not finish.");
    }, STOP_TIMEOUT_MS);
  }

  cancel(): void {
    if (this.#state !== "recording" && this.#state !== "stopping") return;
    this.#discard();
    this.#setState("cancelled");
  }

  #discard(): void {
    this.#clearTimers();
    const recorder = this.#recorder;
    this.#recorder = null;
    this.#recordingId = null;
    try {
      if (this.#state === "recording") recorder?.stop();
    } catch {
      // recorder may already be stopped
    }
    this.#blobParts = [];
    this.#bytes = 0;
    this.#chunkCount = 0;
    this.#stopTracks();
  }

  #finalize(): void {
    if (this.#state !== "stopping" || !this.#recordingId || !this.#dimensions || !this.#bytes || !this.#durationMs) {
      this.#fail("recording_incomplete", "The browser stopped unexpectedly or returned an incomplete recording.");
      return;
    }
    this.#clearTimers();
    this.#stopTracks();
    const recordingId = this.#recordingId;
    const recorder = this.#recorder;
    this.#recorder = null;
    this.#recordingId = null;
    const containerMime = normalizeContainerMime(recorder?.mimeType || this.#recorderMime);
    const result: RecordingResult = {
      recording_id: recordingId,
      mime: containerMime,
      recorder_mime: recorder?.mimeType || this.#recorderMime,
      size_bytes: this.#bytes,
      width: this.#dimensions.width,
      height: this.#dimensions.height,
      duration_ms: this.#durationMs,
      chunks: this.#chunkCount,
      stop_reason: this.#stopReason,
      truncated: false,
      warnings: [...this.#warnings],
    };
    this.#setState("stopped");
    this.#deps.onStop?.(result);
  }

  /** Test/inspection helper: current accumulated bytes. */
  get bytes(): number {
    return this.#bytes;
  }

  /** Test/inspection helper: bounded aggregate Blob of captured chunks. */
  blob(): Blob {
    const type = normalizeContainerMime(this.#recorderMime);
    return new Blob(this.#blobParts, { type });
  }
}

export function createOffscreenRecorder(deps: RecorderDeps = {}): OffscreenRecorder {
  return new OffscreenRecorder(deps);
}

export { MAX_VIDEO_BYTES };

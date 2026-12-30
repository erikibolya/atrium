/**
 * Bounded MediaRecorder pipeline core for tab recording (P5-04).
 *
 * The offscreen document owns the tab media stream and the MediaRecorder; this DOM-free core
 * enforces explicit start/stop/cancel, duration/size/frame/resolution/fps caps, chunked delivery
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
  /** Maximum frame count (default fps * duration cap, capped by server frame cap). */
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
  fps: number;
  frame_count: number;
  chunks: number;
  stop_reason: StopReason;
  truncated: boolean;
  warnings: RecordingWarning[];
}

export type RecorderState = "idle" | "recording" | "stopping" | "stopped" | "cancelled" | "error";

export interface MediaStreamTrackLike {
  kind?: string;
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

function trackSettings(stream: MediaStreamLike): { width: number; height: number; fps: number } {
  const tracks = typeof stream.getVideoTracks === "function" ? stream.getVideoTracks() : stream.getTracks();
  const video = tracks.find((track) => !track.kind || track.kind === "video") ?? tracks[0];
  const settings = video?.getSettings?.() ?? {};
  const positive = (value: unknown): number | null =>
    typeof value === "number" && Number.isFinite(value) && value > 0 ? value : null;
  return {
    width: positive(settings.width) ?? 1280,
    height: positive(settings.height) ?? 720,
    fps: positive(settings.frameRate) ?? 30,
  };
}

export class OffscreenRecorder {
  readonly #deps: RecorderDeps;
  #state: RecorderState = "idle";
  #recordingId: string | null = null;
  #config: RecordingConfig = resolveRecordingConfig();
  #stream: MediaStreamLike | null = null;
  #recorder: MediaRecorderLike | null = null;
  #startedAt = 0;
  #blobParts: Blob[] = [];
  #bytes = 0;
  #chunkCount = 0;
  #durationTimer: unknown = null;
  #warningTimer: unknown = null;
  #warnings: RecordingWarning[] = [];
  #stopReason: StopReason = "user";
  #truncated = false;
  #stopping = false;
  #dimensions = { width: 1280, height: 720, fps: 30 };
  #recorderMime = "video/webm";
  #durationWarningSent = false;
  #sizeWarningSent = false;

  constructor(deps: RecorderDeps = {}) {
    this.#deps = deps;
  }

  get state(): RecorderState {
    return this.#state;
  }

  #now(): number {
    return this.#deps.nowMs?.() ?? Date.now();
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

  #stopTracks(): void {
    if (!this.#stream) return;
    for (const track of this.#stream.getTracks()) {
      try {
        track.stop();
      } catch {
        // track may already be stopped
      }
    }
  }

  #clearTimers(): void {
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
    const settings = trackSettings(input.stream);
    if (settings.width > config.maxWidth || settings.height > config.maxHeight) {
      for (const track of input.stream.getTracks()) {
        try {
          track.stop();
        } catch {
          // ignore
        }
      }
      const code = "recording_resolution_exceeded";
      const message = "Tab resolution exceeds the configured recording cap.";
      this.#setState("error");
      this.#deps.onError?.(code, message);
      return { ok: false, code, message };
    }
    const fps = Math.min(settings.fps, config.fps);
    const effectiveMaxDuration = Math.min(
      config.maxDurationMs,
      Math.max(1, Math.floor((config.maxFrameCount / Math.max(0.001, fps)) * 1000)),
    );
    if (effectiveMaxDuration <= 0) {
      const code = "recording_invalid_config";
      const message = "Recording frame cap leaves no recordable duration.";
      this.#setState("error");
      this.#deps.onError?.(code, message);
      return { ok: false, code, message };
    }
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
      for (const track of input.stream.getTracks()) {
        try {
          track.stop();
        } catch {
          // ignore
        }
      }
      const code = "recording_unavailable";
      const message = "MediaRecorder could not start for this tab.";
      this.#setState("error");
      this.#deps.onError?.(code, message);
      return { ok: false, code, message };
    }
    this.#recordingId = input.recordingId;
    this.#config = { ...config, maxDurationMs: effectiveMaxDuration };
    this.#stream = input.stream;
    this.#recorder = recorder;
    this.#recorderMime = recorder.mimeType || mime;
    this.#dimensions = { width: Math.round(settings.width), height: Math.round(settings.height), fps };
    this.#startedAt = this.#now();
    this.#blobParts = [];
    this.#bytes = 0;
    this.#chunkCount = 0;
    this.#warnings = [];
    this.#stopReason = "user";
    this.#truncated = false;
    this.#stopping = false;
    this.#durationWarningSent = false;
    this.#sizeWarningSent = false;
    recorder.ondataavailable = (event) => this.#onData(event.data);
    recorder.onerror = () => this.#fail("recording_failed", "The browser recorder failed.");
    recorder.onstop = () => this.#onRecorderStop();
    try {
      recorder.start(config.timesliceMs);
    } catch {
      return this.#fail("recording_unavailable", "MediaRecorder could not start for this tab.");
    }
    this.#setState("recording");
    const warningDelay = Math.max(1, Math.round(effectiveMaxDuration * config.warnAtRatio));
    this.#warningTimer = this.#setTimer(() => {
      if (this.#state !== "recording") return;
      if (!this.#durationWarningSent) {
        this.#durationWarningSent = true;
        this.#warn("duration_warning", "Recording is approaching the duration cap.");
      }
    }, warningDelay);
    this.#durationTimer = this.#setTimer(() => {
      if (this.#state !== "recording") return;
      this.#warn("cap_reached", "Duration cap reached; stopping recording.");
      this.stop("duration_cap");
    }, effectiveMaxDuration);
    return { ok: true };
  }

  #onData(data: Blob | null | undefined): void {
    if (!data || data.size === 0) return;
    if (this.#state !== "recording" && this.#state !== "stopping") return;
    if (this.#stopping && this.#state === "stopping") {
      // Still collect final dataavailable emitted during recorder.stop() until onstop fires.
    }
    const remaining = this.#config.maxSizeBytes - this.#bytes;
    if (data.size > remaining) {
      // Keep only the bytes that fit within the hard client cap; drop the overflow chunk.
      this.#truncated = true;
      this.#stopReason = this.#stopReason === "user" ? "size_cap" : this.#stopReason;
      if (remaining > 0) {
        // A Blob slice keeps the partial prefix within the configured cap.
        const part = data.slice(0, remaining, data.type);
        this.#appendPart(part);
      }
      if (!this.#warnings.some((warning) => warning.code === "cap_reached")) {
        this.#warn("cap_reached", "Size cap reached; stopping recording.");
      }
      if (this.#state === "recording") this.stop("size_cap");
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
    this.#clearTimers();
    this.#stopTracks();
    this.#stopReason = "error";
    this.#recorder = null;
    this.#setState("error");
    this.#deps.onError?.(code, message);
    return { ok: false, code, message };
  }

  stop(reason: StopReason = "user"): void {
    if (this.#state !== "recording") return;
    this.#stopReason = reason;
    this.#stopping = true;
    this.#clearTimers();
    this.#setState("stopping");
    try {
      this.#recorder?.stop();
    } catch {
      this.#finalize();
    }
  }

  cancel(): void {
    if (this.#state !== "recording" && this.#state !== "stopping") return;
    this.#stopping = false;
    this.#clearTimers();
    const recorder = this.#recorder;
    this.#recorder = null;
    this.#recordingId = null;
    this.#setState("cancelled");
    try {
      recorder?.stop();
    } catch {
      // recorder may already be stopped
    }
    this.#blobParts = [];
    this.#bytes = 0;
    this.#chunkCount = 0;
    this.#stopTracks();
  }

  #onRecorderStop(): void {
    if (this.#state === "cancelled") return;
    this.#finalize();
  }

  #finalize(): void {
    if (this.#state === "stopped" || this.#state === "cancelled" || this.#state === "error") return;
    this.#clearTimers();
    this.#stopTracks();
    const recordingId = this.#recordingId;
    const recorder = this.#recorder;
    this.#recorder = null;
    if (!recordingId) {
      this.#setState("error");
      return;
    }
    const elapsed = Math.max(1, Math.round(this.#now() - this.#startedAt));
    const durationMs = Math.min(this.#config.maxDurationMs, elapsed);
    if (elapsed > this.#config.maxDurationMs) {
      this.#truncated = true;
      if (this.#stopReason === "user") this.#stopReason = "duration_cap";
    }
    const fps = this.#dimensions.fps;
    let frameCount = Math.max(1, Math.round((durationMs / 1000) * fps));
    if (frameCount > this.#config.maxFrameCount) {
      frameCount = this.#config.maxFrameCount;
      this.#truncated = true;
      if (this.#stopReason === "user") this.#stopReason = "frame_cap";
    }
    const containerMime = normalizeContainerMime(recorder?.mimeType || this.#recorderMime);
    const result: RecordingResult = {
      recording_id: recordingId,
      mime: containerMime,
      recorder_mime: recorder?.mimeType || this.#recorderMime,
      size_bytes: this.#bytes,
      width: this.#dimensions.width,
      height: this.#dimensions.height,
      duration_ms: durationMs,
      fps,
      frame_count: frameCount,
      chunks: this.#chunkCount,
      stop_reason: this.#stopReason,
      truncated: this.#truncated,
      warnings: [...this.#warnings],
    };
    this.#setState("stopped");
    this.#deps.onStop?.(result);
    this.#recordingId = null;
    this.#stream = null;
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

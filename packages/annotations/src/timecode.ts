/**
 * Video timecode helpers. Video timecodes are integer milliseconds from media start
 * (docs/CONTRACTS.md §1.2, §8.2). Marker times use `{ at_ms }`, ranges use
 * `{ start_ms, end_ms }` with `0 <= start_ms < end_ms <= duration_ms`.
 */
import type { Annotation, VideoMarkerTime, VideoRangeTime, VideoTime } from "./types.js";

export const DEFAULT_MARKER_TOLERANCE_MS = 150;

function requireIntegerMs(value: number, label: string): void {
  if (typeof value !== "number" || !Number.isFinite(value) || !Number.isInteger(value)) {
    throw new RangeError(`${label} must be an integer number of milliseconds.`);
  }
}

function requireFiniteNonNegative(value: number, label: string): void {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    throw new RangeError(`${label} must be a finite number.`);
  }
}

/** True when value is an integer number of milliseconds (may be negative; see helpers). */
export function isIntegerMs(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value) && Number.isInteger(value);
}

/** Convert seconds (e.g. HTMLMediaElement.currentTime) to integer milliseconds. */
export function secondsToMs(seconds: number): number {
  requireFiniteNonNegative(seconds, "seconds");
  if (seconds < 0) throw new RangeError("seconds must not be negative.");
  return Math.round(seconds * 1000);
}

/** Convert integer milliseconds to seconds. */
export function msToSeconds(ms: number): number {
  requireIntegerMs(ms, "ms");
  if (ms < 0) throw new RangeError("ms must not be negative.");
  return ms / 1000;
}

/** Clamp/round an arbitrary time value into `[0, durationMs]` as integer milliseconds. */
export function clampTimecode(ms: number, durationMs: number): number {
  requireFiniteNonNegative(ms, "ms");
  requireFiniteNonNegative(durationMs, "durationMs");
  const max = Math.max(0, Math.floor(durationMs));
  return Math.min(max, Math.max(0, Math.round(ms)));
}

/** Format integer milliseconds as `MM:SS.mmm` (or `HH:MM:SS.mmm` from one hour). */
export function formatTimecode(ms: number): string {
  requireIntegerMs(ms, "ms");
  if (ms < 0) throw new RangeError("ms must not be negative.");
  const hours = Math.floor(ms / 3_600_000);
  const minutes = Math.floor((ms % 3_600_000) / 60_000);
  const seconds = Math.floor((ms % 60_000) / 1000);
  const millis = ms % 1000;
  const mm = String(minutes).padStart(2, "0");
  const ss = String(seconds).padStart(2, "0");
  const mmm = String(millis).padStart(3, "0");
  if (hours > 0) return `${String(hours).padStart(2, "0")}:${mm}:${ss}.${mmm}`;
  return `${mm}:${ss}.${mmm}`;
}

/** Parse `MM:SS.mmm` or `HH:MM:SS.mmm` (fractional digits optional) into integer ms. */
export function parseTimecode(text: string): number {
  if (typeof text !== "string") throw new TypeError("text must be a string");
  const match = /^(?:(\d+):)?(\d{1,2}):(\d{2})(?:\.(\d{1,3}))?$/.exec(text.trim());
  if (!match) throw new Error("Invalid timecode; expected MM:SS.mmm or HH:MM:SS.mmm.");
  const hoursText = match[1];
  const minutes = Number.parseInt(match[2]!, 10);
  const seconds = Number.parseInt(match[3]!, 10);
  if (seconds > 59) throw new Error("Invalid timecode: seconds must be below 60.");
  let hours = 0;
  if (hoursText !== undefined) {
    if (minutes > 59) throw new Error("Invalid timecode: minutes must be below 60 when hours are set.");
    hours = Number.parseInt(hoursText, 10);
  }
  const fraction = match[4] ?? "";
  const millis = fraction ? Number.parseInt(fraction.padEnd(3, "0"), 10) : 0;
  const total = ((hours * 60 + minutes) * 60 + seconds) * 1000 + millis;
  if (!Number.isSafeInteger(total)) throw new RangeError("Timecode is too large.");
  return total;
}

/** Build a validated video marker time (`0 <= at_ms <= duration_ms` when duration given). */
export function makeMarkerTime(atMs: number, durationMs?: number): VideoMarkerTime {
  requireIntegerMs(atMs, "atMs");
  if (atMs < 0) throw new RangeError("atMs must not be negative.");
  if (durationMs !== undefined) {
    requireIntegerMs(durationMs, "durationMs");
    if (durationMs < 0) throw new RangeError("durationMs must not be negative.");
    if (atMs > durationMs) throw new RangeError("atMs must not exceed durationMs.");
  }
  return { at_ms: atMs };
}

/** Build a validated video range time (`0 <= start_ms < end_ms <= duration_ms`). */
export function makeRangeTime(
  startMs: number,
  endMs: number,
  durationMs?: number,
): VideoRangeTime {
  requireIntegerMs(startMs, "startMs");
  requireIntegerMs(endMs, "endMs");
  if (startMs < 0) throw new RangeError("startMs must not be negative.");
  if (endMs <= startMs) throw new RangeError("endMs must be greater than startMs.");
  if (durationMs !== undefined) {
    requireIntegerMs(durationMs, "durationMs");
    if (durationMs < 0) throw new RangeError("durationMs must not be negative.");
    if (endMs > durationMs) throw new RangeError("endMs must not exceed durationMs.");
  }
  return { start_ms: startMs, end_ms: endMs };
}

export function isMarkerTime(time: VideoTime): time is VideoMarkerTime {
  return Object.prototype.hasOwnProperty.call(time, "at_ms");
}

export function isRangeTime(time: VideoTime): time is VideoRangeTime {
  return Object.prototype.hasOwnProperty.call(time, "start_ms");
}

/**
 * Inclusive time span of an annotation's timecode in ms, or null when the annotation has no time.
 * Marker spans are zero-width at `at_ms`.
 */
export function annotationTimeSpan(annotation: Pick<Annotation, "time">): {
  startMs: number;
  endMs: number;
} | null {
  const time = annotation.time;
  if (!time) return null;
  if (isMarkerTime(time)) return { startMs: time.at_ms, endMs: time.at_ms };
  return { startMs: time.start_ms, endMs: time.end_ms };
}

/**
 * Whether an annotation is visible at playback time `atMs`:
 * - no `time` (screenshot captures): always visible
 * - range: inclusive `start_ms <= atMs <= end_ms`
 * - marker: within `markerToleranceMs` of `at_ms`
 */
export function annotationVisibleAt(
  annotation: Pick<Annotation, "time">,
  atMs: number,
  markerToleranceMs: number = DEFAULT_MARKER_TOLERANCE_MS,
): boolean {
  const time = annotation.time;
  if (!time) return true;
  requireFiniteNonNegative(atMs, "atMs");
  requireFiniteNonNegative(markerToleranceMs, "markerToleranceMs");
  if (isMarkerTime(time)) {
    return Math.abs(atMs - time.at_ms) <= markerToleranceMs;
  }
  return atMs >= time.start_ms && atMs <= time.end_ms;
}

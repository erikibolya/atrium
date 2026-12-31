/**
 * Pure video timeline helpers shared by the side-panel timeline UI, overlay video annotations
 * and tests (P5-04). All timecodes are integer milliseconds from media start and bounded by
 * `duration_ms` (docs/CONTRACTS.md §8.2). Kept DOM-free.
 */
import {
  CaptureValidationError,
  clampTimecode,
  formatTimecode,
  isMarkerTime,
  msToSeconds,
  newUuidV7,
  nextPinNumber,
  validateAnnotation,
  type Annotation,
  type AnnotationStyle,
  type ValidationIssue,
  type VideoTime,
} from "@atrium/annotations";

export const MIN_TIMELINE_ZOOM = 1;
export const MAX_TIMELINE_ZOOM = 16;

export interface TimelineView {
  zoom: number;
  /** Left edge of the visible window in milliseconds (clamped to duration). */
  panMs: number;
}

export interface TimelineWindow {
  durationMs: number;
  zoom: number;
  startMs: number;
  endMs: number;
  spanMs: number;
}

export function resetTimelineView(): TimelineView {
  return { zoom: 1, panMs: 0 };
}

function normalizeDuration(durationMs: number): number {
  if (!Number.isFinite(durationMs) || durationMs <= 0) return 1;
  return Math.max(1, Math.floor(durationMs));
}

export function clampTimelineZoom(zoom: number): number {
  if (!Number.isFinite(zoom)) return MIN_TIMELINE_ZOOM;
  return Math.min(MAX_TIMELINE_ZOOM, Math.max(MIN_TIMELINE_ZOOM, zoom));
}

export function timelineWindow(durationMs: number, view: TimelineView): TimelineWindow {
  const duration = normalizeDuration(durationMs);
  const zoom = clampTimelineZoom(view.zoom);
  const spanMs = Math.max(1, Math.round(duration / zoom));
  const maxStart = Math.max(0, duration - spanMs);
  const pan = Number.isFinite(view.panMs) ? view.panMs : 0;
  const startMs = Math.min(maxStart, Math.max(0, Math.round(pan)));
  return { durationMs: duration, zoom, startMs, endMs: Math.min(duration, startMs + spanMs), spanMs };
}

export function clampTimelinePan(panMs: number, durationMs: number, zoom: number): number {
  const window = timelineWindow(durationMs, { zoom, panMs });
  return window.startMs;
}

/** Change zoom keeping `anchorMs` at the same relative position in the visible window. */
export function zoomTimelineAt(
  view: TimelineView,
  factor: number,
  anchorMs: number,
  durationMs: number,
): TimelineView {
  const duration = normalizeDuration(durationMs);
  const before = timelineWindow(duration, view);
  const anchor = Math.min(duration, Math.max(0, Math.round(anchorMs)));
  const relative = (anchor - before.startMs) / before.spanMs;
  const zoom = clampTimelineZoom(view.zoom * factor);
  const nextSpan = Math.max(1, Math.round(duration / zoom));
  const start = Math.round(anchor - relative * nextSpan);
  const maxStart = Math.max(0, duration - nextSpan);
  return { zoom, panMs: Math.min(maxStart, Math.max(0, start)) };
}

export function panTimeline(view: TimelineView, deltaMs: number, durationMs: number): TimelineView {
  const zoom = clampTimelineZoom(view.zoom);
  const window = timelineWindow(durationMs, { zoom, panMs: view.panMs + deltaMs });
  return { zoom, panMs: window.startMs };
}

export function stepFrameTime(
  currentMs: number,
  direction: -1 | 1,
  fps: number | undefined,
  durationMs: number,
  frames: number = 1,
): number {
  const duration = normalizeDuration(durationMs);
  const safeFps = fps !== undefined && Number.isFinite(fps) && fps > 0 ? Math.min(fps, 240) : 30;
  const frameMs = Math.max(1, Math.round(1000 / safeFps));
  return clampTimecode(currentMs + direction * frameMs * Math.max(1, Math.trunc(frames)), duration);
}

export function playbackAdvance(currentMs: number, elapsedMs: number, durationMs: number): number {
  const duration = normalizeDuration(durationMs);
  const delta = Number.isFinite(elapsedMs) && elapsedMs > 0 ? elapsedMs : 0;
  return clampTimecode(currentMs + delta, duration);
}

export function timelineKeyStep(
  currentMs: number,
  key: string,
  fps: number | undefined,
  durationMs: number,
  shiftKey = false,
): number {
  const frames = shiftKey ? 10 : 1;
  if (key === "ArrowLeft") return stepFrameTime(currentMs, -1, fps, durationMs, frames);
  if (key === "ArrowRight") return stepFrameTime(currentMs, 1, fps, durationMs, frames);
  if (key === "Home") return 0;
  if (key === "End") return normalizeDuration(durationMs);
  const current = clampTimecode(currentMs, durationMs);
  return current;
}

export function percentOfWindow(ms: number, window: TimelineWindow): number {
  const clamped = Math.min(window.endMs, Math.max(window.startMs, ms));
  return ((clamped - window.startMs) / window.spanMs) * 100;
}

export function windowPercentToMs(percent: number, window: TimelineWindow): number {
  const clamped = Math.min(100, Math.max(0, Number.isFinite(percent) ? percent : 0));
  return clampTimecode(window.startMs + (clamped / 100) * window.spanMs, window.durationMs);
}

export type TimelineMarkerKind = "marker" | "range";

export interface TimelineMarkerLayout {
  id: string;
  annotation: Annotation;
  kind: TimelineMarkerKind;
  startMs: number;
  endMs: number;
  leftPercent: number;
  widthPercent: number;
  visible: boolean;
}

export function timelineAnnotationKind(annotation: Annotation): TimelineMarkerKind | null {
  if (!annotation.time) return null;
  return isMarkerTime(annotation.time) ? "marker" : "range";
}

export function timelineMarkerLayouts(
  annotations: readonly Annotation[],
  durationMs: number,
  view: TimelineView,
): TimelineMarkerLayout[] {
  const window = timelineWindow(durationMs, view);
  const result: TimelineMarkerLayout[] = [];
  for (const annotation of annotations) {
    const time = annotation.time;
    if (!time) continue;
    const isMarker = isMarkerTime(time);
    const startMs = isMarker ? time.at_ms : time.start_ms;
    const endMs = isMarker ? time.at_ms : time.end_ms;
    const leftPercent = percentOfWindow(startMs, window);
    const rightPercent = percentOfWindow(endMs, window);
    const visible = endMs >= window.startMs && startMs <= window.endMs;
    const widthPercent = isMarker ? 0 : Math.max(0.5, rightPercent - leftPercent);
    result.push({
      id: annotation.id,
      annotation,
      kind: isMarker ? "marker" : "range",
      startMs,
      endMs,
      leftPercent: Math.min(100, Math.max(0, leftPercent)),
      widthPercent: Math.min(100 - Math.min(100, Math.max(0, leftPercent)), widthPercent),
      visible,
      });
  }
  return result;
}

export function markerLabel(annotation: Annotation): string {
  if (!annotation.time) return "";
  return isMarkerTime(annotation.time)
    ? formatTimecode(annotation.time.at_ms)
    : `${formatTimecode(annotation.time.start_ms)}–${formatTimecode(annotation.time.end_ms)}`;
}

export function timecodeToSeconds(ms: number): number {
  return msToSeconds(clampTimecode(ms, Math.max(0, ms)));
}

export interface AddTimelineAnnotationOptions {
  color: string;
  note?: string;
  stroke_width?: number;
  opacity?: number;
  id?: string;
}

function defaultStyle(options: AddTimelineAnnotationOptions): AnnotationStyle {
  return {
    color: options.color,
    stroke_width: options.stroke_width ?? 0.003,
    opacity: options.opacity ?? 1,
  };
}

function validateVideoAnnotation(
  candidate: unknown,
  durationMs: number,
): Annotation {
  const checked = validateAnnotation(candidate, { kind: "video", duration_ms: durationMs });
  if (!checked.ok) throw new CaptureValidationError(checked.issues);
  return checked.value;
}

/** Create a timecoded video marker annotation (default numbered pin at center). */
export function createVideoMarkerAnnotation(
  item: { annotations: readonly Annotation[] },
  atMs: number,
  durationMs: number,
  options: AddTimelineAnnotationOptions,
): Annotation {
  const at = clampTimecode(atMs, durationMs);
  const base = {
    id: options.id ?? newUuidV7(),
    style: defaultStyle(options),
    time: { at_ms: at },
    ...(options.note !== undefined ? { note: options.note } : {}),
  };
  const candidate = {
    ...base,
    type: "pin",
    x: 0.5,
    y: 0.5,
    number: nextPinNumber(item.annotations),
  };
  return validateVideoAnnotation(candidate, durationMs);
}

export interface AddRangeOptions extends AddTimelineAnnotationOptions {
  startMs?: number;
  endMs?: number;
}

function rangeBounds(
  startMs: number | undefined,
  endMs: number | undefined,
  durationMs: number,
): { start_ms: number; end_ms: number } {
  const duration = normalizeDuration(durationMs);
  const issues: ValidationIssue[] = [];
  if (startMs !== undefined && (!Number.isInteger(startMs) || !Number.isFinite(startMs) || startMs < 0 || startMs > duration)) {
    issues.push({ location: "body", path: "/time/start_ms", code: "out_of_range", message: "Invalid range start." });
  }
  if (endMs !== undefined && (!Number.isInteger(endMs) || !Number.isFinite(endMs) || endMs <= 0 || endMs > duration)) {
    issues.push({ location: "body", path: "/time/end_ms", code: "out_of_range", message: "Invalid range end." });
  }
  if (issues.length > 0) throw new CaptureValidationError(issues);
  const start = startMs ?? 0;
  const end = endMs ?? Math.min(duration, start + Math.min(3_000, duration));
  if (end <= start) {
    throw new CaptureValidationError([
      { location: "body", path: "/time/start_ms", code: "out_of_range", message: "Range time must satisfy start_ms < end_ms." },
    ]);
  }
  return { start_ms: start, end_ms: end };
}

/** Create a timecoded video range annotation (default normalized rectangle). */
export function createVideoRangeAnnotation(
  item: { annotations: readonly Annotation[] },
  durationMs: number,
  options: AddRangeOptions,
): Annotation {
  const time: VideoTime = rangeBounds(options.startMs, options.endMs, durationMs);
  const candidate = {
    id: options.id ?? newUuidV7(),
    type: "rectangle",
    x: 0.1,
    y: 0.1,
    width: 0.8,
    height: 0.8,
    style: defaultStyle(options),
    time,
    ...(options.note !== undefined ? { note: options.note } : {}),
  };
  return validateVideoAnnotation(candidate, durationMs);
}

/** Validate an explicit start/end pair from timeline inputs against the media duration. */
export function validateRangeInputs(
  startMs: number,
  endMs: number,
  durationMs: number,
): { ok: true; start_ms: number; end_ms: number } | { ok: false; message: string } {
  const duration = normalizeDuration(durationMs);
  if (!Number.isFinite(startMs) || !Number.isFinite(endMs) || !Number.isInteger(startMs) || !Number.isInteger(endMs)) {
    return { ok: false, message: "Range start and end must be integer milliseconds." };
  }
  if (startMs < 0 || endMs > duration) {
    return { ok: false, message: "Range must stay within the media duration." };
  }
  if (startMs >= endMs) {
    return { ok: false, message: "Range start must be before range end." };
  }
  return { ok: true, start_ms: startMs, end_ms: endMs };
}

/**
 * Extension-local recording/video/trace drafts (P5-04).
 *
 * Screenshot drafts keep using the canonical `@atrium/annotations` CaptureDraft schema and
 * `atrium.drafts.v1`. Recording/trace drafts live in an extension-owned store
 * (`atrium.recordings.v1`) with injectable storage and an injectable media blob store, so the
 * video bytes never sit in chrome.storage.local. Every draft is validated and redacted
 * (metadata + trace document) before persistence/export/upload, then mapped to the strict P5-02
 * `CaptureUploadMetadata` shape for multipart submission with `mediaBlob`/`traceBlob`.
 */
import {
  CAPTURE_SCHEMA_VERSION,
  CaptureValidationError,
  MAX_ANNOTATIONS_PER_CAPTURE,
  MAX_LAST_ERROR_LENGTH,
  MAX_NOTE_LENGTH,
  MAX_PAGE_TITLE_LENGTH,
  MAX_SUMMARY_LENGTH,
  MAX_URL_LENGTH,
  isUuidV7,
  newUuidV7,
  validateAnnotation,
  type Annotation,
  type CaptureKind,
  type ValidationIssue,
  type Viewport,
} from "@atrium/annotations";
import type { CaptureUploadMetadata } from "./api.ts";
import {
  redactSecrets,
  redactDraftForUpload as redactScreenshotDraft,
} from "./redaction.ts";
import { defaultLocalStorage, type StorageAreaLike } from "./storage.ts";
import {
  TRACE_MAX_BYTES_DEFAULT,
  TRACE_MAX_ENTRIES_DEFAULT,
  TRACE_MAX_STRING_CHARS_DEFAULT,
  TraceScrubError,
  redactTraceDocument,
  scrubTraceDocument,
  validateTraceDocument,
  type TraceDocument,
  type TraceSummary,
} from "../background/recording-trace.ts";

export const RECORDINGS_STORAGE_KEY = "atrium.recordings.v1";
export const RECORDING_STATE_STORAGE_KEY = "atrium.recording.state.v1";
export const RECORDING_SESSION_STORAGE_KEY = "atrium.recording.session.v1";
export const RECORDINGS_SCHEMA_VERSION = 1 as const;
export const RECORDING_STATE_SCHEMA_VERSION = 1 as const;
export const RECORDING_SESSION_SCHEMA_VERSION = 1 as const;
export const MAX_RECORDING_DRAFTS = 3;
export const MAX_TRACE_DRAFTS = 5;
export const MAX_VIDEO_BYTES = 500 * 1024 * 1024;
export const MAX_VIDEO_DURATION_MS = 3_600_000;
export const MAX_VIDEO_DIMENSION = 16_384;
export const MAX_VIDEO_FPS = 240;
export const MAX_VIDEO_FRAME_COUNT = 3_600_000;
export const MAX_INLINE_MEDIA_DATA_URL_CHARS = 8 * 1024 * 1024;
export const MAX_INLINE_MEDIA_BYTES = 2 * 1024 * 1024;

export type RecordingUploadState = "local" | "failed";
export type RecordingMime = "video/webm" | "video/mp4";
export type FrameGap = { start_ms: number; end_ms: number };

export function validFrameGap(value: unknown, durationMs: number | null): value is FrameGap {
  if (!isRecord(value) || Object.keys(value).length !== 2 || durationMs === null) return false;
  const { start_ms: start, end_ms: end } = value;
  return typeof start === "number" && Number.isInteger(start) && start >= 0 &&
    typeof end === "number" && Number.isInteger(end) && end <= durationMs && end - start >= 1_000;
}

export interface RecordingMediaInfo {
  mime: RecordingMime;
  size_bytes: number;
  width: number;
  height: number;
  duration_ms: number;
  fps?: number;
  frame_count?: number;
}

export interface RecordingDraft {
  schema_version: typeof RECORDINGS_SCHEMA_VERSION;
  draft_id: string;
  created_at: string;
  updated_at: string;
  kind: "video";
  source: "extension";
  project_id: string | null;
  task_id: string | null;
  url: string;
  page_title: string;
  viewport: Viewport;
  media: RecordingMediaInfo;
  /** Final verified IndexedDB revision. Absent on legacy drafts and portable exports. */
  media_revision?: string;
  /** Recorder clock at Stop. Kept in the draft and offline export only. */
  capture_elapsed_ms?: number;
  /** No positive endpoint was available; the timeline uses the recorder clock. */
  timeline_estimated?: true;
  /** Largest measured interval of at least one second between WebM frames. */
  frame_gap?: FrameGap;
  annotations: Annotation[];
  summary: string;
  upload_state: RecordingUploadState;
  last_error?: string;
  /** Optional scrubbed trace attached while recording. */
  trace?: TraceDocument;
  /** Optional inline video data URL (used for small offline-export fixtures). */
  media_data_url?: string;
  /** True when the binary video was omitted from an offline export because of its size. */
  media_omitted?: boolean;
}

export interface TraceDraft {
  schema_version: typeof RECORDINGS_SCHEMA_VERSION;
  draft_id: string;
  created_at: string;
  updated_at: string;
  kind: "trace";
  source: "extension";
  project_id: string | null;
  task_id: string | null;
  url: string;
  page_title: string;
  viewport: Viewport;
  media: { width: number; height: number };
  annotations: Annotation[];
  summary: string;
  upload_state: RecordingUploadState;
  last_error?: string;
  trace: TraceDocument;
}

export type RecordingDraftLike = RecordingDraft | TraceDraft;

export interface RecordingStore {
  schema_version: typeof RECORDINGS_SCHEMA_VERSION;
  active_id: string | null;
  recordings: RecordingDraft[];
  traces: TraceDraft[];
}

export function emptyRecordingStore(): RecordingStore {
  return { schema_version: RECORDINGS_SCHEMA_VERSION, active_id: null, recordings: [], traces: [] };
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function truncate(value: string, maxLength: number): string {
  return value.length > maxLength ? value.slice(0, maxLength) : value;
}

function isoNow(now: Date | string | number = new Date()): string {
  if (now instanceof Date) return now.toISOString();
  if (typeof now === "number") return new Date(now).toISOString();
  const parsed = Date.parse(now);
  return Number.isFinite(parsed) ? new Date(parsed).toISOString() : new Date().toISOString();
}

function invalid(path: string, code: ValidationIssue["code"], message: string): CaptureValidationError {
  return new CaptureValidationError([{ location: "body", path, code, message }]);
}

function validateTimestamp(value: unknown, path: string, issues: ValidationIssue[]): void {
  if (typeof value !== "string" || !Number.isFinite(Date.parse(value))) {
    issues.push({ location: "body", path, code: "invalid_format", message: "Must be an RFC 3339 timestamp." });
  }
}

function validateUuidOrNull(value: unknown, path: string, issues: ValidationIssue[]): void {
  if (value === null) return;
  if (!isUuidV7(value)) {
    issues.push({ location: "body", path, code: "invalid_format", message: "Must be a UUIDv7 or null." });
  }
}

function validateViewportField(value: unknown, prefix: string, issues: ValidationIssue[]): void {
  if (!isRecord(value)) {
    issues.push({ location: "body", path: prefix, code: "invalid_format", message: "Viewport must be an object." });
    return;
  }
  const allowed = ["width", "height", "device_scale_factor", "scroll_x", "scroll_y"];
  for (const key of Object.keys(value)) {
    if (!allowed.includes(key)) {
      issues.push({ location: "body", path: `${prefix}/${key}`, code: "unknown_field", message: "Unknown viewport field." });
    }
  }
  for (const key of ["width", "height"] as const) {
    const v = value[key];
    if (typeof v !== "number" || !Number.isInteger(v) || v <= 0) {
      issues.push({ location: "body", path: `${prefix}/${key}`, code: "out_of_range", message: "Must be a positive integer." });
    }
  }
  const dsf = value.device_scale_factor;
  if (typeof dsf !== "number" || !Number.isFinite(dsf) || dsf <= 0 || dsf > 8) {
    issues.push({ location: "body", path: `${prefix}/device_scale_factor`, code: "out_of_range", message: "Must be finite and in (0, 8]." });
  }
  for (const key of ["scroll_x", "scroll_y"] as const) {
    const v = value[key];
    if (typeof v !== "number" || !Number.isFinite(v) || v < 0) {
      issues.push({ location: "body", path: `${prefix}/${key}`, code: "out_of_range", message: "Must be finite and non-negative." });
    }
  }
}

function validateAnnotationsForKind(
  value: unknown,
  kind: CaptureKind,
  durationMs: number | null,
  prefix: string,
  issues: ValidationIssue[],
): Annotation[] {
  if (!Array.isArray(value)) {
    issues.push({ location: "body", path: prefix, code: "invalid_format", message: "Annotations must be an array." });
    return [];
  }
  if (value.length > MAX_ANNOTATIONS_PER_CAPTURE) {
    issues.push({ location: "body", path: prefix, code: "out_of_range", message: `At most ${MAX_ANNOTATIONS_PER_CAPTURE} annotations are allowed.` });
  }
  const result: Annotation[] = [];
  const seenIds = new Set<string>();
  const pins: number[] = [];
  value.slice(0, MAX_ANNOTATIONS_PER_CAPTURE).forEach((item, index) => {
    const path = `${prefix}/${index}`;
    const checked = validateAnnotation(item, {
      kind,
      duration_ms: kind === "video" ? durationMs : null,
      path,
    });
    if (!checked.ok) {
      issues.push(...checked.issues);
      return;
    }
    const annotation = checked.value;
    if (seenIds.has(annotation.id)) {
      issues.push({ location: "body", path: `${path}/id`, code: "invalid_format", message: "Annotation ids must be unique." });
    }
    seenIds.add(annotation.id);
    if (annotation.type === "pin") pins.push(annotation.number);
    result.push(annotation);
  });
  const sortedPins = [...pins].sort((a, b) => a - b);
  for (let i = 0; i < sortedPins.length; i += 1) {
    if (sortedPins[i] !== i + 1) {
      issues.push({ location: "body", path: `${prefix}/pins`, code: "out_of_range", message: "Pin numbers must be unique 1..n." });
      break;
    }
  }
  return result;
}

function validateCommonText(
  raw: Record<string, unknown>,
  issues: ValidationIssue[],
): void {
  if (typeof raw.url !== "string") {
    issues.push({ location: "body", path: "/url", code: "required", message: "URL is required." });
  } else if (raw.url.length > MAX_URL_LENGTH) {
    issues.push({ location: "body", path: "/url", code: "too_long", message: `URL must be at most ${MAX_URL_LENGTH} characters.` });
  }
  if (typeof raw.page_title !== "string") {
    issues.push({ location: "body", path: "/page_title", code: "required", message: "Page title is required." });
  } else if (raw.page_title.length > MAX_PAGE_TITLE_LENGTH) {
    issues.push({ location: "body", path: "/page_title", code: "too_long", message: `Page title must be at most ${MAX_PAGE_TITLE_LENGTH} characters.` });
  }
  if (typeof raw.summary !== "string") {
    issues.push({ location: "body", path: "/summary", code: "required", message: "Summary is required." });
  } else if (raw.summary.length > MAX_SUMMARY_LENGTH) {
    issues.push({ location: "body", path: "/summary", code: "too_long", message: `Summary must be at most ${MAX_SUMMARY_LENGTH} characters.` });
  }
  if (raw.last_error !== undefined) {
    if (typeof raw.last_error !== "string") {
      issues.push({ location: "body", path: "/last_error", code: "invalid_format", message: "last_error must be a string." });
    } else if (raw.last_error.length > MAX_LAST_ERROR_LENGTH) {
      issues.push({ location: "body", path: "/last_error", code: "too_long", message: `last_error must be at most ${MAX_LAST_ERROR_LENGTH} characters.` });
    }
  }
  if (raw.upload_state !== "local" && raw.upload_state !== "failed") {
    issues.push({ location: "body", path: "/upload_state", code: "invalid_enum", message: "upload_state must be local or failed." });
  }
}

function validateTraceField(value: unknown, path: string, issues: ValidationIssue[]): TraceDocument | null {
  if (value === undefined) return null;
  const result = validateTraceDocument(value);
  if (!result.ok) {
    for (const issue of result.issues) {
      issues.push({
        location: "body",
        path: `${path}${issue.path}`,
        code: issue.code as ValidationIssue["code"],
        message: issue.message,
      });
    }
    return null;
  }
  return result.value ?? null;
}

export function validateRecordingDraft(input: unknown): RecordingDraft {
  const issues: ValidationIssue[] = [];
  if (!isRecord(input)) throw invalid("", "invalid_format", "Recording draft must be an object.");
  const allowed = [
    "schema_version",
    "draft_id",
    "created_at",
    "updated_at",
    "kind",
    "source",
    "project_id",
    "task_id",
    "url",
    "page_title",
    "viewport",
    "media",
    "media_revision",
    "capture_elapsed_ms",
    "timeline_estimated",
    "frame_gap",
    "annotations",
    "summary",
    "upload_state",
    "last_error",
    "trace",
    "media_data_url",
    "media_omitted",
  ];
  for (const key of Object.keys(input)) {
    if (!allowed.includes(key)) {
      issues.push({ location: "body", path: `/${key}`, code: "unknown_field", message: "Unknown recording draft field." });
    }
  }
  if (input.schema_version !== RECORDINGS_SCHEMA_VERSION) {
    issues.push({ location: "body", path: "/schema_version", code: "invalid_enum", message: "Recording draft schema_version must be 1." });
  }
  if (!isUuidV7(input.draft_id)) {
    issues.push({ location: "body", path: "/draft_id", code: "invalid_format", message: "draft_id must be a UUIDv7." });
  }
  validateTimestamp(input.created_at, "/created_at", issues);
  validateTimestamp(input.updated_at, "/updated_at", issues);
  if (input.kind !== "video") {
    issues.push({ location: "body", path: "/kind", code: "invalid_enum", message: "Recording draft kind must be video." });
  }
  if (input.source !== "extension") {
    issues.push({ location: "body", path: "/source", code: "invalid_enum", message: "Recording draft source must be extension." });
  }
  validateUuidOrNull(input.project_id, "/project_id", issues);
  validateUuidOrNull(input.task_id, "/task_id", issues);
  validateCommonText(input, issues);
  validateViewportField(input.viewport, "/viewport", issues);

  let durationMs: number | null = null;
  if (!isRecord(input.media)) {
    issues.push({ location: "body", path: "/media", code: "required", message: "Recording media metadata is required." });
  } else {
    const media = input.media;
    for (const key of Object.keys(media)) {
      if (!["mime", "size_bytes", "width", "height", "duration_ms", "fps", "frame_count"].includes(key)) {
        issues.push({ location: "body", path: `/media/${key}`, code: "unknown_field", message: "Unknown media field." });
      }
    }
    if (media.mime !== "video/webm" && media.mime !== "video/mp4") {
      issues.push({ location: "body", path: "/media/mime", code: "invalid_enum", message: "Media mime must be video/webm or video/mp4." });
    }
    if (typeof media.size_bytes !== "number" || !Number.isInteger(media.size_bytes) || media.size_bytes <= 0 || media.size_bytes > MAX_VIDEO_BYTES) {
      issues.push({ location: "body", path: "/media/size_bytes", code: "out_of_range", message: "Media size must be a positive integer within the 500 MiB cap." });
    }
    for (const key of ["width", "height"] as const) {
      const v = media[key];
      if (typeof v !== "number" || !Number.isInteger(v) || v <= 0 || v > MAX_VIDEO_DIMENSION) {
        issues.push({ location: "body", path: `/media/${key}`, code: "out_of_range", message: `Media ${key} must be a positive integer within the dimension cap.` });
      }
    }
    if (typeof media.duration_ms !== "number" || !Number.isInteger(media.duration_ms) || media.duration_ms <= 0 || media.duration_ms > MAX_VIDEO_DURATION_MS) {
      issues.push({ location: "body", path: "/media/duration_ms", code: "out_of_range", message: "Media duration_ms must be a positive integer within the duration cap." });
    } else {
      durationMs = media.duration_ms;
    }
    if ("fps" in media && (typeof media.fps !== "number" || !Number.isFinite(media.fps) || media.fps <= 0 || media.fps > MAX_VIDEO_FPS)) {
      issues.push({ location: "body", path: "/media/fps", code: "out_of_range", message: "Media fps must be finite and within the frame-rate cap." });
    }
    if ("frame_count" in media && (typeof media.frame_count !== "number" || !Number.isInteger(media.frame_count) || media.frame_count <= 0 || media.frame_count > MAX_VIDEO_FRAME_COUNT)) {
      issues.push({ location: "body", path: "/media/frame_count", code: "out_of_range", message: "Media frame_count must be a positive integer within the frame cap." });
    }
  }
  if ("capture_elapsed_ms" in input && (typeof input.capture_elapsed_ms !== "number" ||
      !Number.isInteger(input.capture_elapsed_ms) || input.capture_elapsed_ms < 1 ||
      input.capture_elapsed_ms > MAX_VIDEO_DURATION_MS)) {
    issues.push({ location: "body", path: "/capture_elapsed_ms", code: "out_of_range", message: "Invalid recording time." });
  }
  if ("timeline_estimated" in input && (input.timeline_estimated !== true || input.capture_elapsed_ms !== durationMs)) {
    issues.push({ location: "body", path: "/timeline_estimated", code: "invalid_format", message: "An estimated timeline must use the recording time." });
  }
  if ("frame_gap" in input && (!isRecord(input.media) || input.media.mime !== "video/webm" ||
      input.timeline_estimated || !validFrameGap(input.frame_gap, durationMs))) {
    issues.push({ location: "body", path: "/frame_gap", code: "invalid_format", message: "Invalid WebM frame interval." });
  }
  validateAnnotationsForKind(input.annotations, "video", durationMs, "/annotations", issues);
  validateTraceField(input.trace, "/trace", issues);
  if ("media_revision" in input && (!isUuidV7(input.media_revision) ||
      input.media_data_url !== undefined || input.media_omitted)) {
    issues.push({ location: "body", path: "/media_revision", code: "invalid_format",
      message: "Only a locally stored recording may reference a UUIDv7 media revision." });
  }
  if (input.media_data_url !== undefined) {
    if (
      typeof input.media_data_url !== "string" ||
      input.media_data_url.length > MAX_INLINE_MEDIA_DATA_URL_CHARS ||
      !/^data:video\/(webm|mp4);base64,[A-Za-z0-9+/]+={0,2}$/.test(input.media_data_url)
    ) {
      issues.push({ location: "body", path: "/media_data_url", code: "invalid_format", message: "media_data_url must be a bounded video data URL." });
    }
  }
  if (input.media_omitted !== undefined && typeof input.media_omitted !== "boolean") {
    issues.push({ location: "body", path: "/media_omitted", code: "invalid_format", message: "media_omitted must be a boolean." });
  }
  if (issues.length > 0) throw new CaptureValidationError(issues);
  return input as unknown as RecordingDraft;
}

export function recordingTimelineWarning(draft: RecordingDraft): string | null {
  if (draft.timeline_estimated) return "recording_timeline_estimated";
  if (draft.capture_elapsed_ms !== undefined &&
      Math.abs(draft.capture_elapsed_ms - draft.media.duration_ms) >= 1_000) {
    return `recording_timeline_difference:${draft.media.duration_ms}`;
  }
  return null;
}

export function validateTraceDraft(input: unknown): TraceDraft {
  const issues: ValidationIssue[] = [];
  if (!isRecord(input)) throw invalid("", "invalid_format", "Trace draft must be an object.");
  const allowed = [
    "schema_version",
    "draft_id",
    "created_at",
    "updated_at",
    "kind",
    "source",
    "project_id",
    "task_id",
    "url",
    "page_title",
    "viewport",
    "media",
    "annotations",
    "summary",
    "upload_state",
    "last_error",
    "trace",
  ];
  for (const key of Object.keys(input)) {
    if (!allowed.includes(key)) {
      issues.push({ location: "body", path: `/${key}`, code: "unknown_field", message: "Unknown trace draft field." });
    }
  }
  if (input.schema_version !== RECORDINGS_SCHEMA_VERSION) {
    issues.push({ location: "body", path: "/schema_version", code: "invalid_enum", message: "Trace draft schema_version must be 1." });
  }
  if (!isUuidV7(input.draft_id)) {
    issues.push({ location: "body", path: "/draft_id", code: "invalid_format", message: "draft_id must be a UUIDv7." });
  }
  validateTimestamp(input.created_at, "/created_at", issues);
  validateTimestamp(input.updated_at, "/updated_at", issues);
  if (input.kind !== "trace") {
    issues.push({ location: "body", path: "/kind", code: "invalid_enum", message: "Trace draft kind must be trace." });
  }
  if (input.source !== "extension") {
    issues.push({ location: "body", path: "/source", code: "invalid_enum", message: "Trace draft source must be extension." });
  }
  validateUuidOrNull(input.project_id, "/project_id", issues);
  validateUuidOrNull(input.task_id, "/task_id", issues);
  validateCommonText(input, issues);
  validateViewportField(input.viewport, "/viewport", issues);
  if (!isRecord(input.media)) {
    issues.push({ location: "body", path: "/media", code: "required", message: "Trace media dimensions are required." });
  } else {
    for (const key of Object.keys(input.media)) {
      if (key !== "width" && key !== "height") {
        issues.push({ location: "body", path: `/media/${key}`, code: "unknown_field", message: "Unknown trace media field." });
      }
    }
    for (const key of ["width", "height"] as const) {
      const v = input.media[key];
      if (typeof v !== "number" || !Number.isInteger(v) || v <= 0 || v > MAX_VIDEO_DIMENSION) {
        issues.push({ location: "body", path: `/media/${key}`, code: "out_of_range", message: `Media ${key} must be a positive integer.` });
      }
    }
  }
  validateAnnotationsForKind(input.annotations, "trace", null, "/annotations", issues);
  if (input.trace === undefined) {
    issues.push({ location: "body", path: "/trace", code: "required", message: "Trace document is required." });
  } else {
    validateTraceField(input.trace, "/trace", issues);
  }
  if (issues.length > 0) throw new CaptureValidationError(issues);
  return input as unknown as TraceDraft;
}

export function validateRecordingItem(input: unknown): RecordingDraft | TraceDraft {
  if (!isRecord(input)) throw invalid("", "invalid_format", "Recording item must be an object.");
  return input.kind === "trace" ? validateTraceDraft(input) : validateRecordingDraft(input);
}

// ------------------------------------------------------------------ redaction

function redactAnnotations(annotations: readonly Annotation[]): Annotation[] {
  return annotations.map((annotation) =>
    annotation.note === undefined
      ? annotation
      : { ...annotation, note: truncate(redactSecrets(annotation.note), MAX_NOTE_LENGTH) },
  );
}

export function redactRecordingDraftForUpload(draft: RecordingDraft): RecordingDraft {
  const next: RecordingDraft = {
    ...draft,
    url: truncate(redactSecrets(draft.url), MAX_URL_LENGTH),
    page_title: truncate(redactSecrets(draft.page_title), MAX_PAGE_TITLE_LENGTH),
    summary: truncate(redactSecrets(draft.summary), MAX_SUMMARY_LENGTH),
    annotations: redactAnnotations(draft.annotations),
    ...(draft.last_error !== undefined
      ? { last_error: truncate(redactSecrets(draft.last_error), MAX_LAST_ERROR_LENGTH) }
      : {}),
  };
  if (draft.trace !== undefined) {
    next.trace = redactTraceDocument(draft.trace);
  }
  return next;
}

export function redactTraceDraftForUpload(draft: TraceDraft): TraceDraft {
  return {
    ...draft,
    url: truncate(redactSecrets(draft.url), MAX_URL_LENGTH),
    page_title: truncate(redactSecrets(draft.page_title), MAX_PAGE_TITLE_LENGTH),
    summary: truncate(redactSecrets(draft.summary), MAX_SUMMARY_LENGTH),
    annotations: redactAnnotations(draft.annotations),
    ...(draft.last_error !== undefined
      ? { last_error: truncate(redactSecrets(draft.last_error), MAX_LAST_ERROR_LENGTH) }
      : {}),
    trace: redactTraceDocument(draft.trace),
  };
}

export function redactRecordingItemForUpload(item: RecordingDraftLike): RecordingDraftLike {
  return item.kind === "trace" ? redactTraceDraftForUpload(item) : redactRecordingDraftForUpload(item);
}

export function redactScreenshotDraftForExport(draft: Parameters<typeof redactScreenshotDraft>[0]) {
  return redactScreenshotDraft(draft);
}

// ------------------------------------------------------------------ store

function normalizeItem(raw: unknown): RecordingDraftLike | null {
  try {
    const item = validateRecordingItem(raw);
    return redactRecordingItemForUpload(item);
  } catch {
    return null;
  }
}

export function normalizeRecordingStore(raw: unknown): RecordingStore {
  if (!isRecord(raw) || !Array.isArray(raw.recordings) || !Array.isArray(raw.traces)) {
    return emptyRecordingStore();
  }
  const recordings: RecordingDraft[] = [];
  const traces: TraceDraft[] = [];
  const seen = new Set<string>();
  for (const entry of raw.recordings) {
    const item = normalizeItem(entry);
    if (!item || item.kind !== "video" || seen.has(item.draft_id)) continue;
    seen.add(item.draft_id);
    recordings.push(item);
    if (recordings.length >= MAX_RECORDING_DRAFTS) break;
  }
  for (const entry of raw.traces) {
    const item = normalizeItem(entry);
    if (!item || item.kind !== "trace" || seen.has(item.draft_id)) continue;
    seen.add(item.draft_id);
    traces.push(item);
    if (traces.length >= MAX_TRACE_DRAFTS) break;
  }
  const requestedActive = typeof raw.active_id === "string" ? raw.active_id : null;
  const all = [...recordings, ...traces];
  const activeId =
    requestedActive && all.some((item) => item.draft_id === requestedActive)
      ? requestedActive
      : (all[0]?.draft_id ?? null);
  return {
    schema_version: RECORDINGS_SCHEMA_VERSION,
    active_id: activeId,
    recordings,
    traces,
  };
}

export function allRecordingItems(store: RecordingStore): RecordingDraftLike[] {
  return [...store.recordings, ...store.traces];
}

export function getRecordingItem(store: RecordingStore, id: string): RecordingDraftLike | null {
  return allRecordingItems(store).find((item) => item.draft_id === id) ?? null;
}

export async function loadRecordingStore(
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<RecordingStore> {
  const stored = await storage.get(RECORDINGS_STORAGE_KEY);
  return normalizeRecordingStore(stored[RECORDINGS_STORAGE_KEY]);
}

export async function persistRecordingStore(
  store: RecordingStore,
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<RecordingStore> {
  const normalized = normalizeRecordingStore(store);
  await storage.set({ [RECORDINGS_STORAGE_KEY]: normalized });
  return normalized;
}

export function upsertRecordingItem(
  store: RecordingStore,
  item: RecordingDraftLike,
  options: { activate?: boolean } = {},
): RecordingStore {
  const redacted = redactRecordingItemForUpload(validateRecordingItem(item));
  const recordings = store.recordings.filter((entry) => entry.draft_id !== redacted.draft_id);
  const traces = store.traces.filter((entry) => entry.draft_id !== redacted.draft_id);
  if (redacted.kind === "video") {
    recordings.unshift(redacted);
    while (recordings.length > MAX_RECORDING_DRAFTS) recordings.pop();
  } else {
    traces.unshift(redacted);
    while (traces.length > MAX_TRACE_DRAFTS) traces.pop();
  }
  const all = [...recordings, ...traces];
  const activate = options.activate ?? true;
  const active_id = activate
    ? redacted.draft_id
    : store.active_id && all.some((entry) => entry.draft_id === store.active_id)
      ? store.active_id
      : (all[0]?.draft_id ?? null);
  return {
    schema_version: RECORDINGS_SCHEMA_VERSION,
    active_id,
    recordings,
    traces,
  };
}

export function recordingStoreFull(store: RecordingStore, kind: RecordingDraftLike["kind"]): boolean {
  return kind === "video" ? store.recordings.length >= MAX_RECORDING_DRAFTS : store.traces.length >= MAX_TRACE_DRAFTS;
}

export async function saveRecordingItem(
  item: RecordingDraftLike,
  options: { activate?: boolean } = {},
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<RecordingStore> {
  const store = await loadRecordingStore(storage);
  const existing = getRecordingItem(store, item.draft_id);
  if (existing && existing.kind !== item.kind) throw new Error("Draft ID belongs to another capture.");
  if (!existing && recordingStoreFull(store, item.kind)) {
    throw new Error(`Local ${item.kind} draft limit reached. Upload or delete a draft first.`);
  }
  return persistRecordingStore(upsertRecordingItem(store, item, options), storage);
}

export function removeRecordingItem(store: RecordingStore, id: string): RecordingStore {
  const recordings = store.recordings.filter((entry) => entry.draft_id !== id);
  const traces = store.traces.filter((entry) => entry.draft_id !== id);
  const all = [...recordings, ...traces];
  const active_id =
    store.active_id === id || !all.some((entry) => entry.draft_id === store.active_id)
      ? (all[0]?.draft_id ?? null)
      : store.active_id;
  return {
    schema_version: RECORDINGS_SCHEMA_VERSION,
    active_id,
    recordings,
    traces,
  };
}

export async function deleteRecordingItem(
  id: string,
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<RecordingStore> {
  const store = await loadRecordingStore(storage);
  return persistRecordingStore(removeRecordingItem(store, id), storage);
}

export async function loadRecordingItem(
  id: string,
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<RecordingDraftLike | null> {
  return getRecordingItem(await loadRecordingStore(storage), id);
}

export async function setActiveRecordingItem(
  id: string | null,
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<RecordingStore> {
  const store = await loadRecordingStore(storage);
  if (id !== null && !getRecordingItem(store, id)) {
    throw new Error("Recording draft not found.");
  }
  const all = allRecordingItems(store);
  return persistRecordingStore(
    {
      ...store,
      active_id: id ?? (all[0]?.draft_id ?? null),
    },
    storage,
  );
}

export async function clearRecordingStore(
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<RecordingStore> {
  return persistRecordingStore(emptyRecordingStore(), storage);
}

// ------------------------------------------------------------------ annotations/summary mutations

export function replaceRecordingAnnotations(
  item: RecordingDraftLike,
  annotations: readonly Annotation[],
  now: Date | string | number = new Date(),
): RecordingDraftLike {
  const kind: CaptureKind = item.kind === "video" ? "video" : "trace";
  const issues: ValidationIssue[] = [];
  const checked = validateAnnotationsForKind(
    annotations,
    kind,
    item.kind === "video" ? item.media.duration_ms : null,
    "/annotations",
    issues,
  );
  if (issues.length > 0) throw new CaptureValidationError(issues);
  const updated = { ...item, annotations: checked, updated_at: isoNow(now) } as RecordingDraftLike;
  return redactRecordingItemForUpload(validateRecordingItem(updated));
}

export function updateRecordingAnnotationNote(
  item: RecordingDraftLike,
  annotationId: string,
  note: string,
  now: Date | string | number = new Date(),
): RecordingDraftLike {
  if (typeof note !== "string") throw invalid("/note", "invalid_format", "Note must be plain text.");
  if (note.length > MAX_NOTE_LENGTH) {
    throw invalid("/note", "too_long", `Note must be at most ${MAX_NOTE_LENGTH} characters.`);
  }
  const annotation = item.annotations.find((entry) => entry.id === annotationId);
  if (!annotation) throw invalid("/annotations", "required", "Annotation not found.");
  const annotations = item.annotations.map((entry) => {
    if (entry.id !== annotationId) return entry;
    if (note === "") {
      const { note: _removed, ...rest } = entry;
      return rest as Annotation;
    }
    return { ...entry, note } as Annotation;
  });
  return replaceRecordingAnnotations(item, annotations, now);
}

export function setRecordingSummary(
  item: RecordingDraftLike,
  summary: string,
  now: Date | string | number = new Date(),
): RecordingDraftLike {
  if (typeof summary !== "string") throw invalid("/summary", "invalid_format", "Summary must be plain text.");
  if (summary.length > MAX_SUMMARY_LENGTH) {
    throw invalid("/summary", "too_long", `Summary must be at most ${MAX_SUMMARY_LENGTH} characters.`);
  }
  const updated = { ...item, summary, updated_at: isoNow(now) } as RecordingDraftLike;
  return redactRecordingItemForUpload(validateRecordingItem(updated));
}

export function setRecordingDestination(
  item: RecordingDraftLike,
  destination: { project_id?: string | null; task_id?: string | null },
  now: Date | string | number = new Date(),
): RecordingDraftLike {
  const next = { ...item, updated_at: isoNow(now) } as RecordingDraftLike;
  if (destination.project_id !== undefined) {
    if (destination.project_id !== null && !isUuidV7(destination.project_id)) {
      throw invalid("/project_id", "invalid_format", "project_id must be a UUIDv7 or null.");
    }
    next.project_id = destination.project_id;
  }
  if (destination.task_id !== undefined) {
    if (destination.task_id !== null && !isUuidV7(destination.task_id)) {
      throw invalid("/task_id", "invalid_format", "task_id must be a UUIDv7 or null.");
    }
    next.task_id = destination.task_id;
  }
  return redactRecordingItemForUpload(validateRecordingItem(next));
}

// ------------------------------------------------------------------ upload metadata

export interface RecordingUploadOptions {
  task_id?: string | null;
  round_kind?: "intake" | "revision";
  source_client?: string;
}

export function recordingItemToUploadMetadata(
  item: RecordingDraftLike,
  options: RecordingUploadOptions = {},
): CaptureUploadMetadata {
  const valid = redactRecordingItemForUpload(validateRecordingItem(item));
  const taskId = options.task_id !== undefined ? options.task_id : valid.task_id;
  if (taskId !== null && taskId !== undefined && !isUuidV7(taskId)) {
    throw invalid("/task_id", "invalid_format", "task_id must be a UUIDv7 or null.");
  }
  const common: CaptureUploadMetadata = {
    schema_version: CAPTURE_SCHEMA_VERSION,
    kind: valid.kind === "video" ? "video" : "trace",
    source: "extension",
    viewport: { ...valid.viewport },
    media:
      valid.kind === "video"
        ? {
            width: valid.media.width,
            height: valid.media.height,
            duration_ms: valid.media.duration_ms,
            ...(valid.media.fps !== undefined && { fps: valid.media.fps }),
            ...(valid.media.frame_count !== undefined && { frame_count: valid.media.frame_count }),
          }
        : { width: valid.media.width, height: valid.media.height },
    annotations: valid.annotations,
    source_client: options.source_client ?? "extension",
  };
  if (valid.url !== "") common.url = valid.url;
  if (valid.page_title !== "") common.page_title = valid.page_title;
  if (valid.summary !== "") common.summary = valid.summary;
  if (taskId) common.task_id = taskId;
  if (options.round_kind) common.round_kind = options.round_kind;
  return common;
}

// ------------------------------------------------------------------ status + session

export type RecordingState = "idle" | "recording" | "processing" | "ready" | "error";

export interface RecordingStatusError {
  code: string;
  message: string;
}

export interface RecordingStatus {
  schema_version: typeof RECORDING_STATE_SCHEMA_VERSION;
  state: RecordingState;
  kind: "video" | "trace" | null;
  recording_id: string | null;
  tab_id: number | null;
  started_at: number | null;
  elapsed_ms: number;
  warnings: string[];
  error: RecordingStatusError | null;
  draft_id: string | null;
  debugger_active: boolean;
  max_duration_ms: number | null;
  trace_entries: { console: number; network: number; actions: number };
}

export function idleRecordingStatus(): RecordingStatus {
  return {
    schema_version: RECORDING_STATE_SCHEMA_VERSION,
    state: "idle",
    kind: null,
    recording_id: null,
    tab_id: null,
    started_at: null,
    elapsed_ms: 0,
    warnings: [],
    error: null,
    draft_id: null,
    debugger_active: false,
    max_duration_ms: null,
    trace_entries: { console: 0, network: 0, actions: 0 },
  };
}

export function normalizeRecordingStatus(raw: unknown): RecordingStatus {
  if (!isRecord(raw)) return idleRecordingStatus();
  const states: RecordingState[] = ["idle", "recording", "processing", "ready", "error"];
  const state = states.includes(raw.state as RecordingState) ? (raw.state as RecordingState) : "idle";
  const kind = raw.kind === "video" || raw.kind === "trace" ? raw.kind : null;
  const warnings = Array.isArray(raw.warnings)
    ? raw.warnings
        .filter((entry): entry is string => typeof entry === "string")
        .slice(0, 10)
        .map((entry) => truncate(redactSecrets(entry), 200))
    : [];
  let error: RecordingStatusError | null = null;
  if (isRecord(raw.error) && typeof raw.error.code === "string") {
    error = {
      code: truncate(redactSecrets(raw.error.code), 64),
      message: truncate(redactSecrets(typeof raw.error.message === "string" ? raw.error.message : ""), 500),
    };
  }
  const traceRaw = isRecord(raw.trace_entries) ? raw.trace_entries : {};
  const count = (value: unknown): number =>
    typeof value === "number" && Number.isInteger(value) && value >= 0 ? Math.min(value, TRACE_MAX_ENTRIES_DEFAULT) : 0;
  return {
    schema_version: RECORDING_STATE_SCHEMA_VERSION,
    state,
    kind,
    recording_id: typeof raw.recording_id === "string" && raw.recording_id ? raw.recording_id : null,
    tab_id: typeof raw.tab_id === "number" && Number.isInteger(raw.tab_id) ? raw.tab_id : null,
    started_at: typeof raw.started_at === "number" && Number.isFinite(raw.started_at) ? raw.started_at : null,
    elapsed_ms:
      typeof raw.elapsed_ms === "number" && Number.isFinite(raw.elapsed_ms) && raw.elapsed_ms >= 0
        ? Math.round(Math.min(raw.elapsed_ms, MAX_VIDEO_DURATION_MS + 10_000))
        : 0,
    warnings,
    error,
    draft_id: typeof raw.draft_id === "string" && raw.draft_id ? raw.draft_id : null,
    debugger_active: raw.debugger_active === true,
    max_duration_ms:
      typeof raw.max_duration_ms === "number" && Number.isFinite(raw.max_duration_ms) && raw.max_duration_ms > 0
        ? Math.round(raw.max_duration_ms)
        : null,
    trace_entries: {
      console: count(traceRaw.console),
      network: count(traceRaw.network),
      actions: count(traceRaw.actions),
    },
  };
}

export async function loadRecordingStatus(
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<RecordingStatus> {
  const stored = await storage.get(RECORDING_STATE_STORAGE_KEY);
  return normalizeRecordingStatus(stored[RECORDING_STATE_STORAGE_KEY]);
}

export async function persistRecordingStatus(
  status: RecordingStatus,
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<RecordingStatus> {
  const normalized = normalizeRecordingStatus(status);
  await storage.set({ [RECORDING_STATE_STORAGE_KEY]: normalized });
  return normalized;
}

export interface RecordingSession {
  schema_version: typeof RECORDING_SESSION_SCHEMA_VERSION;
  recording_id: string;
  kind: "video" | "trace";
  tab_id: number;
  window_id: number;
  started_at: number;
  attach_trace: boolean;
  url: string;
  page_title: string;
  viewport: Viewport;
  media_key: string | null;
  media_revision?: string;
  bytes_received: number;
  chunks: number;
}

export function normalizeRecordingSession(raw: unknown): RecordingSession | null {
  if (!isRecord(raw)) return null;
  if (raw.schema_version !== RECORDING_SESSION_SCHEMA_VERSION) return null;
  if (typeof raw.recording_id !== "string" || !raw.recording_id) return null;
  if (raw.kind !== "video" && raw.kind !== "trace") return null;
  if (typeof raw.tab_id !== "number" || typeof raw.window_id !== "number") return null;
  if (typeof raw.started_at !== "number" || !Number.isFinite(raw.started_at)) return null;
  const viewportIssues: ValidationIssue[] = [];
  validateViewportField(raw.viewport, "/viewport", viewportIssues);
  const viewport: Viewport = viewportIssues.length === 0
    ? ({ ...(raw.viewport as Viewport) } as Viewport)
    : { width: 1280, height: 720, device_scale_factor: 1, scroll_x: 0, scroll_y: 0 };
  return {
    schema_version: RECORDING_SESSION_SCHEMA_VERSION,
    recording_id: raw.recording_id,
    kind: raw.kind,
    tab_id: Math.trunc(raw.tab_id),
    window_id: Math.trunc(raw.window_id),
    started_at: raw.started_at,
    attach_trace: raw.attach_trace === true,
    url: truncate(redactSecrets(typeof raw.url === "string" ? raw.url : ""), MAX_URL_LENGTH),
    page_title: truncate(redactSecrets(typeof raw.page_title === "string" ? raw.page_title : ""), MAX_PAGE_TITLE_LENGTH),
    viewport,
    media_key: typeof raw.media_key === "string" && raw.media_key ? raw.media_key : null,
    ...(isUuidV7(raw.media_revision) && { media_revision: raw.media_revision }),
    bytes_received:
      typeof raw.bytes_received === "number" && Number.isFinite(raw.bytes_received) && raw.bytes_received >= 0
        ? Math.round(raw.bytes_received)
        : 0,
    chunks: typeof raw.chunks === "number" && Number.isInteger(raw.chunks) && raw.chunks >= 0 ? raw.chunks : 0,
  };
}

export async function loadRecordingSession(
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<RecordingSession | null> {
  const stored = await storage.get(RECORDING_SESSION_STORAGE_KEY);
  return normalizeRecordingSession(stored[RECORDING_SESSION_STORAGE_KEY]);
}

export async function persistRecordingSession(
  session: RecordingSession | null,
  storage: StorageAreaLike = defaultLocalStorage(),
): Promise<void> {
  if (session === null) {
    if (storage.remove) {
      try {
        await storage.remove(RECORDING_SESSION_STORAGE_KEY);
        return;
      } catch { /* fall back to a tombstone */ }
    }
    await storage.set({ [RECORDING_SESSION_STORAGE_KEY]: null });
    return;
  }
  await storage.set({ [RECORDING_SESSION_STORAGE_KEY]: normalizeRecordingSession(session) });
}

// ------------------------------------------------------------------ media blob store

interface ChunkGuard {
  expectedRevision: string | null;
  revision: string;
}

function canAppend(guard: ChunkGuard, current: unknown, parts: unknown): boolean {
  if (!isUuidV7(guard.revision) || guard.revision === guard.expectedRevision) return false;
  // Legacy recordings can have bytes but no revision. Never claim them as a new recording.
  return guard.expectedRevision === null
    ? current === undefined && parts === undefined
    : isUuidV7(guard.expectedRevision) && current === guard.expectedRevision && Array.isArray(parts) && parts.length > 0;
}

export interface RecordingMediaStore {
  put(key: string, blob: Blob): Promise<void>;
  appendChunk(key: string, chunk: Blob, guard?: ChunkGuard): Promise<number>;
  get(key: string): Promise<Blob | null>;
  revision(key: string): Promise<string | null>;
  delete(key: string, expectedRevision?: string | null): Promise<void>;
}

function joinRecordingParts(parts: Blob[]): Blob | null {
  const type = parts[0]?.type;
  if (!parts.every(part => part instanceof Blob && part.size > 0 && part.type === type)) return null;
  return new Blob(parts, { type });
}

export class MemoryRecordingMediaStore implements RecordingMediaStore {
  readonly #revisions = new Map<string, string>();
  readonly #items = new Map<string, Blob[]>();
  readonly #sizes = new Map<string, number>();

  async put(key: string, blob: Blob): Promise<void> {
    this.#revisions.set(key, newUuidV7());
    this.#items.set(key, [blob]);
    this.#sizes.set(key, blob.size);
  }

  async appendChunk(key: string, chunk: Blob, guard?: ChunkGuard): Promise<number> {
    if (guard && !canAppend(guard, this.#revisions.get(key), this.#items.get(key))) {
      throw new Error("Recording media revision mismatch.");
    }
    this.#revisions.set(key, guard?.revision ?? newUuidV7());
    const parts = this.#items.get(key) ?? [];
    parts.push(chunk);
    this.#items.set(key, parts);
    const total = parts.reduce((sum, part) => sum + part.size, 0);
    this.#sizes.set(key, total);
    return total;
  }

  async get(key: string): Promise<Blob | null> {
    const parts = this.#items.get(key);
    if (!parts || parts.length === 0) return null;
    return joinRecordingParts(parts);
  }

  async revision(key: string) {
    return this.#revisions.get(key) ?? null;
  }

  async delete(key: string, expectedRevision?: string | null): Promise<void> {
    if (expectedRevision !== undefined && (this.#revisions.get(key) ?? null) !== expectedRevision) return;
    this.#revisions.delete(key);
    this.#items.delete(key);
    this.#sizes.delete(key);
  }

  size(key: string): number {
    return this.#sizes.get(key) ?? 0;
  }
}

const MEDIA_DB_NAME = "atrium-capture-media";
const MEDIA_STORE_NAME = "recordings";

function openMediaDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const factory = (globalThis as { indexedDB?: IDBFactory }).indexedDB;
    if (!factory) {
      reject(new Error("IndexedDB is unavailable."));
      return;
    }
    const request = factory.open(MEDIA_DB_NAME, 1);
    request.onupgradeneeded = () => {
      const db = request.result;
      if (!db.objectStoreNames.contains(MEDIA_STORE_NAME)) {
        db.createObjectStore(MEDIA_STORE_NAME);
      }
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("IndexedDB open failed."));
  });
}

async function idbTransaction<T>(
  mode: IDBTransactionMode,
  action: (store: IDBObjectStore) => IDBRequest<T> | void,
): Promise<T | undefined> {
  const db = await openMediaDb();
  try {
    return await new Promise<T | undefined>((resolve, reject) => {
      const tx = db.transaction(MEDIA_STORE_NAME, mode, { durability: "strict" });
      const store = tx.objectStore(MEDIA_STORE_NAME);
      let request: IDBRequest<T> | void;
      try {
        request = action(store);
      } catch (error) {
        tx.abort();
        reject(error);
        return;
      }
      tx.oncomplete = () => resolve(request ? request.result : undefined);
      tx.onerror = () => reject(tx.error ?? new Error("IndexedDB transaction failed."));
      tx.onabort = () => reject(tx.error ?? new Error("IndexedDB transaction aborted."));
    });
  } finally {
    db.close();
  }
}

/** Durable recording media store backed by IndexedDB (chrome.storage.local is too small). */
export class IndexedDbRecordingMediaStore implements RecordingMediaStore {
  async put(key: string, blob: Blob): Promise<void> {
    await idbTransaction("readwrite", (store) => {
      store.put([blob], key);
      store.put(newUuidV7(), ["revision", key]);
    });
  }

  async appendChunk(key: string, chunk: Blob, guard?: ChunkGuard): Promise<number> {
    const expected = guard && { ...guard };
    const db = await openMediaDb();
    try {
      return await new Promise<number>((resolve, reject) => {
        const tx = db.transaction(MEDIA_STORE_NAME, "readwrite");
        const store = tx.objectStore(MEDIA_STORE_NAME);
        // Requests run in order within this readwrite transaction.
        const current = expected ? store.get(["revision", key]) : undefined;
        const getReq = store.get(key);
        let total = chunk.size;
        getReq.onsuccess = () => {
          if (expected && !canAppend(expected, current?.result, getReq.result)) {
            tx.abort();
            reject(new Error("Recording media revision mismatch."));
            return;
          }
          const existing = Array.isArray(getReq.result) ? (getReq.result as Blob[]) : [];
          const parts = [...existing, chunk];
          total = parts.reduce((sum, part) => sum + part.size, 0);
          store.put(parts, key);
          store.put(expected?.revision ?? newUuidV7(), ["revision", key]);
        };
        tx.oncomplete = () => resolve(total);
        // A request error bubbles before tx.error is set. Let IndexedDB abort
        // the transaction and report its cause, including commit-time quota.
        tx.onabort = () => reject(tx.error ?? new Error("IndexedDB append aborted."));
      });
    } finally {
      db.close();
    }
  }

  async get(key: string): Promise<Blob | null> {
    const parts = await idbTransaction<Blob[]>("readonly", (store) => store.get(key));
    if (!Array.isArray(parts) || parts.length === 0) return null;
    return joinRecordingParts(parts);
  }

  // Array keys cannot collide with the legacy string keys for Blob[].
  // Checking in the delete transaction also protects chunks written outside
  // the service worker's serialized metadata updates.
  async revision(key: string): Promise<string | null> {
    return await idbTransaction<string>("readonly", store => store.get(["revision", key])) ?? null;
  }

  async delete(key: string, expectedRevision?: string | null): Promise<void> {
    await idbTransaction("readwrite", (store) => {
      const revisionKey = ["revision", key];
      const current = store.get(revisionKey);
      current.onsuccess = () => {
        if (expectedRevision !== undefined && (current.result ?? null) !== expectedRevision) return;
        store.delete(key);
        store.delete(revisionKey);
      };
    });
  }
}

export function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

export function base64ToBytes(base64: string): Uint8Array {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

export async function blobToDataUrl(blob: Blob): Promise<string> {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  const mime = blob.type && blob.type.startsWith("video/") ? blob.type.split(";")[0] : "video/webm";
  return `data:${mime};base64,${bytesToBase64(bytes)}`;
}

export function dataUrlToBlob(dataUrl: string): Blob {
  const match = /^data:([^;,]+);base64,(.*)$/.exec(dataUrl);
  if (!match) throw invalid("/media", "invalid_format", "Invalid media data URL.");
  const mime = match[1] ?? "application/octet-stream";
  const bytes = base64ToBytes(match[2] ?? "");
  const copy = new Uint8Array(bytes.length);
  copy.set(bytes);
  return new Blob([copy.buffer], { type: mime });
}

/** A Blob is immutable, but the IDB record under its key can change during an asynchronous read. */
export async function readStoredRecording(
  item: RecordingDraft,
  store: Pick<RecordingMediaStore, "revision" | "get">,
): Promise<{ revision: string | null; blob: Blob | null } | null> {
  if (item.media_data_url !== undefined || item.media_omitted) return null;
  const id = item.draft_id;
  const [before, blob] = await Promise.all([store.revision(id), store.get(id)]);
  if (item.media_revision !== undefined && before !== item.media_revision) return null;
  if (await store.revision(id) !== before) return null;
  return { revision: before, blob };
}

export async function recordingItemBlob(
  item: RecordingDraftLike,
  mediaStore?: RecordingMediaStore | null,
): Promise<Blob | null> {
  if (item.kind !== "video" || item.media_omitted) return null;
  const blob = typeof item.media_data_url === "string"
    ? item.media_revision === undefined ? dataUrlToBlob(item.media_data_url) : null
    : mediaStore && (await readStoredRecording(item, mediaStore))?.blob;
  if (!(blob instanceof Blob) || !blob.size || blob.size !== item.media.size_bytes ||
      blob.type.split(";")[0] !== item.media.mime) return null;
  return blob;
}

export async function attachExportMedia(
  item: RecordingDraftLike,
  mediaStore: RecordingMediaStore | null | undefined,
  maxInlineBytes: number = MAX_INLINE_MEDIA_BYTES,
): Promise<RecordingDraftLike> {
  if (item.kind !== "video") return item;
  const blob = await recordingItemBlob(item, mediaStore);
  const { media_revision: _local, media_data_url: _removed, ...metadata } = item;
  if (!blob || blob.size > maxInlineBytes) {
    return { ...metadata, media_omitted: true };
  }
  return { ...metadata, media_data_url: item.media_data_url ?? await blobToDataUrl(blob) };
}

export function traceSummaryForDocument(document: TraceDocument): TraceSummary {
  return {
    console_count: document.console.length,
    network_count: document.network.length,
    action_count: document.actions.length,
    bytes: new TextEncoder().encode(JSON.stringify(document)).length,
    truncated: false,
    redacted: true,
  };
}

export {
  TRACE_MAX_BYTES_DEFAULT,
  TRACE_MAX_ENTRIES_DEFAULT,
  TRACE_MAX_STRING_CHARS_DEFAULT,
  TraceScrubError,
  scrubTraceDocument,
};

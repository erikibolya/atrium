/**
 * Desktop capture draft construction, validation, redaction and P5-02 upload metadata.
 *
 * Reuses @atrium/annotations schema v1 for annotations/geometry; creates a desktop draft
 * wrapper (`source: "desktop"`, screenshot/video) because the extension `CaptureDraft` type is
 * screenshot/extension-only. Coordinates stay normalized; media/queue fields are trimmed and
 * validated before local save/upload/export.
 */
import {
  MAX_ANNOTATIONS_PER_CAPTURE,
  MAX_LAST_ERROR_LENGTH,
  MAX_NOTE_LENGTH,
  MAX_PAGE_TITLE_LENGTH,
  MAX_SUMMARY_LENGTH,
  MAX_URL_LENGTH,
  RFC3339_MS_UTC_PATTERN,
  UUID_V7_PATTERN,
  isUuidV7,
  newUuidV7,
  stableStringify,
  validateAnnotation,
  type Annotation,
  type Point,
  type Viewport,
} from "@atrium/annotations";
import type {
  CaptureDraftError,
  CaptureDraftIssue,
  CaptureDraftValidation,
  CaptureMode,
  CaptureSnapshot,
  CaptureUploadMetadata,
  CaptureVideoResult,
  DesktopCaptureDraft,
  DesktopDraftEvidence,
  DesktopDraftKind,
  DesktopDraftMedia,
  DesktopDraftMime,
  DesktopDraftUploadState,
  NormalizedRegion,
} from "./types";
import { redactDesktopDraft, redactTraceJson, truncateText } from "./redaction";

export const DESKTOP_DRAFT_SCHEMA_VERSION = 1 as const;
export const MAX_IMAGE_BYTES = 25 * 1024 * 1024;
export const MAX_VIDEO_BYTES = 500 * 1024 * 1024;
export const MAX_TRACE_BYTES = 5 * 1024 * 1024;
export const MAX_CAPTURE_SOURCE_NAME_LENGTH = 200;
export const MAX_DRAFT_IDEMPOTENCY_KEY_LENGTH = 200;
export const MAX_DRAFT_RETRY_COUNT = 100;
export const MAX_DRAFT_ERROR_MESSAGE_LENGTH = MAX_LAST_ERROR_LENGTH;
const MAX_MEDIA_DATA_URL_LENGTH = Math.ceil((MAX_VIDEO_BYTES * 4) / 3) + 128;
const IDEMPOTENCY_PREFIX = "desktop-capture:";
const PNG_DATA_URL_PATTERN = /^data:image\/png;base64,[A-Za-z0-9+/]+={0,2}$/;
const VIDEO_DATA_URL_PATTERN = /^data:video\/(?:webm|mp4);base64,[A-Za-z0-9+/]+={0,2}$/;
const RFC3339_ANY_OFFSET_PATTERN = RFC3339_MS_UTC_PATTERN;
const PRINTABLE_KEY_PATTERN = /^[\x20-\x7e]{1,200}$/;

export function captureModeLabelKey(mode: CaptureMode): "screen" | "window" | "region" {
  return mode;
}

export function nowIso(now: Date): string {
  return now.toISOString();
}

export function defaultIdempotencyKey(draftId: string): string {
  return `${IDEMPOTENCY_PREFIX}${draftId}`;
}

export function isValidRegion(region: unknown): region is NormalizedRegion {
  if (!region || typeof region !== "object") return false;
  const record = region as Record<string, unknown>;
  const keys = Object.keys(record);
  if (keys.some((key) => !["x", "y", "width", "height"].includes(key))) return false;
  for (const key of ["x", "y", "width", "height"]) {
    const value = record[key];
    if (typeof value !== "number" || !Number.isFinite(value)) return false;
  }
  const { x, y, width, height } = record as unknown as NormalizedRegion;
  return x >= 0 && y >= 0 && width > 0 && height > 0 && x + width <= 1.000000001 && y + height <= 1.000000001;
}

export interface ParsedDataUrl {
  mime: string;
  base64: string;
  decodedBytes: number;
}

/** Strict base64 data URL parse; returns null for malformed input or mismatched MIME. */
export function parseMediaDataUrl(dataUrl: string): ParsedDataUrl | null {
  if (typeof dataUrl !== "string" || dataUrl.length === 0) return null;
  if (dataUrl.length > MAX_MEDIA_DATA_URL_LENGTH) return null;
  const match = /^data:([a-z0-9.+-]+\/[a-z0-9.+-]+);base64,([A-Za-z0-9+/]+={0,2})$/.exec(
    dataUrl,
  );
  if (!match) return null;
  const mime = match[1]!;
  const base64 = match[2]!;
  if (base64.length % 4 !== 0) return null;
  let decodedBytes = decodedBase64Length(base64);
  try {
    const decoded = atob(base64);
    decodedBytes = decoded.length;
  } catch {
    return null;
  }
  return { mime, base64, decodedBytes };
}

function decodedBase64Length(base64: string): number {
  const padding = base64.endsWith("==") ? 2 : base64.endsWith("=") ? 1 : 0;
  return (base64.length / 4) * 3 - padding;
}

export function parseRegionOrThrow(region: unknown): NormalizedRegion {
  if (!isValidRegion(region)) {
    throw new CaptureDraftValidationError([
      {
        path: "/region",
        code: "invalid_coordinate",
        message: "Region must be normalized within [0,1] with positive width and height.",
      },
    ]);
  }
  return { x: region.x, y: region.y, width: region.width, height: region.height };
}

export class CaptureDraftValidationError extends Error {
  readonly issues: CaptureDraftIssue[];

  constructor(issues: CaptureDraftIssue[]) {
    super(issues[0]?.message ?? "Invalid desktop capture draft.");
    this.name = "CaptureDraftValidationError";
    this.issues = issues;
  }
}

function makeIssue(
  issues: CaptureDraftIssue[],
  path: string,
  code: CaptureDraftIssue["code"],
  message: string,
): void {
  issues.push({ path, code, message });
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function rejectUnknown(
  record: Record<string, unknown>,
  allowed: readonly string[],
  path: string,
  issues: CaptureDraftIssue[],
): void {
  for (const key of Object.keys(record)) {
    if (!allowed.includes(key)) {
      makeIssue(issues, `${path}/${key}`, "unknown_field", "Unknown field.");
    }
  }
}

function isPositiveInt(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value > 0;
}

export function isValidRfc3339Ms(value: unknown): value is string {
  if (typeof value !== "string" || !RFC3339_ANY_OFFSET_PATTERN.test(value)) return false;
  const parsed = Date.parse(value);
  return Number.isFinite(parsed) && new Date(parsed).toISOString() === value;
}

function validateViewportInto(
  value: unknown,
  path: string,
  issues: CaptureDraftIssue[],
): void {
  if (!isRecord(value)) {
    makeIssue(issues, path, "invalid_format", "Viewport must be an object.");
    return;
  }
  rejectUnknown(
    value,
    ["width", "height", "device_scale_factor", "scroll_x", "scroll_y"],
    path,
    issues,
  );
  if (!isPositiveInt(value.width)) {
    makeIssue(issues, `${path}/width`, "out_of_range", "Viewport width must be a positive integer.");
  }
  if (!isPositiveInt(value.height)) {
    makeIssue(issues, `${path}/height`, "out_of_range", "Viewport height must be a positive integer.");
  }
  if (
    typeof value.device_scale_factor !== "number" ||
    !Number.isFinite(value.device_scale_factor) ||
    value.device_scale_factor <= 0 ||
    value.device_scale_factor > 8
  ) {
    makeIssue(
      issues,
      `${path}/device_scale_factor`,
      "out_of_range",
      "Viewport device_scale_factor must be in (0, 8].",
    );
  }
  for (const key of ["scroll_x", "scroll_y"] as const) {
    if (
      typeof value[key] !== "number" ||
      !Number.isFinite(value[key]) ||
      (value[key] as number) < 0
    ) {
      makeIssue(
        issues,
        `${path}/${key}`,
        "out_of_range",
        "Viewport scroll offsets must be finite and non-negative.",
      );
    }
  }
}

const DRAFT_KEYS = [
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
  "capture_mode",
  "capture_source_id",
  "capture_source_name",
  "media_data_url",
  "trace_json",
  "upload_state",
  "idempotency_key",
  "retry_count",
  "next_attempt_at",
  "last_error",
  "receipt",
] as const;

const UPLOAD_STATES: readonly DesktopDraftUploadState[] = [
  "local",
  "queued",
  "uploading",
  "uploaded",
  "failed",
];

function validateMediaInto(
  value: unknown,
  kind: DesktopDraftKind | null,
  issues: CaptureDraftIssue[],
): void {
  const path = "/media";
  if (!isRecord(value)) {
    makeIssue(issues, path, "invalid_format", "Draft media metadata is required.");
    return;
  }
  rejectUnknown(
    value,
    ["mime", "size_bytes", "width", "height", "duration_ms", "fps", "frame_count"],
    path,
    issues,
  );
  const mime = value.mime;
  if (kind === "video") {
    if (mime !== "video/webm" && mime !== "video/mp4") {
      makeIssue(issues, `${path}/mime`, "invalid_enum", "Video drafts require video/webm or video/mp4.");
    }
  } else if (kind === "screenshot") {
    if (mime !== "image/png") {
      makeIssue(issues, `${path}/mime`, "invalid_enum", "Screenshot drafts require image/png.");
    }
  } else if (
    mime !== "image/png" &&
    mime !== "video/webm" &&
    mime !== "video/mp4"
  ) {
    makeIssue(issues, `${path}/mime`, "invalid_enum", "Unsupported draft media MIME type.");
  }
  if (!isPositiveInt(value.width)) {
    makeIssue(issues, `${path}/width`, "out_of_range", "Media width must be a positive integer.");
  }
  if (!isPositiveInt(value.height)) {
    makeIssue(issues, `${path}/height`, "out_of_range", "Media height must be a positive integer.");
  }
  if (!isPositiveInt(value.size_bytes)) {
    makeIssue(issues, `${path}/size_bytes`, "out_of_range", "Media size_bytes must be a positive integer.");
  } else if (
    typeof mime === "string" &&
    mime.startsWith("image/") &&
    value.size_bytes > MAX_IMAGE_BYTES
  ) {
    makeIssue(issues, `${path}/size_bytes`, "out_of_range", "Image exceeds the 25 MiB local cap.");
  } else if (
    typeof mime === "string" &&
    mime.startsWith("video/") &&
    value.size_bytes > MAX_VIDEO_BYTES
  ) {
    makeIssue(issues, `${path}/size_bytes`, "out_of_range", "Video exceeds the 500 MiB local cap.");
  }
  if (value.duration_ms !== null) {
    if (!isPositiveInt(value.duration_ms)) {
      makeIssue(
        issues,
        `${path}/duration_ms`,
        "out_of_range",
        "duration_ms must be a positive integer or null.",
      );
    }
  }
  if (kind === "video" && value.duration_ms === null) {
    makeIssue(issues, `${path}/duration_ms`, "required", "Video drafts require duration_ms.");
  }
  if (value.fps !== null) {
    if (typeof value.fps !== "number" || !Number.isFinite(value.fps) || value.fps <= 0) {
      makeIssue(issues, `${path}/fps`, "out_of_range", "fps must be a positive finite number or null.");
    }
  }
  if (value.frame_count !== null) {
    if (!isPositiveInt(value.frame_count)) {
      makeIssue(
        issues,
        `${path}/frame_count`,
        "out_of_range",
        "frame_count must be a positive integer or null.",
      );
    }
  }
}

function validateAnnotationsInto(
  value: unknown,
  kind: DesktopDraftKind | null,
  durationMs: number | null,
  issues: CaptureDraftIssue[],
): void {
  if (!Array.isArray(value)) {
    makeIssue(issues, "/annotations", "invalid_format", "Annotations must be an array.");
    return;
  }
  if (value.length > MAX_ANNOTATIONS_PER_CAPTURE) {
    makeIssue(
      issues,
      "/annotations",
      "out_of_range",
      `At most ${MAX_ANNOTATIONS_PER_CAPTURE} annotations are allowed.`,
    );
  }
  const pins = new Set<number>();
  const limit = Math.min(value.length, MAX_ANNOTATIONS_PER_CAPTURE);
  for (let index = 0; index < limit; index += 1) {
    const item = value[index];
    const path = `/annotations/${index}`;
    const result = validateAnnotation(item, {
      kind: kind ?? undefined,
      duration_ms: kind === "video" ? durationMs : null,
      path,
    });
    if (!result.ok) {
      for (const issue of result.issues) {
        makeIssue(issues, issue.path || path, issue.code, issue.message);
      }
      continue;
    }
    if (kind === "screenshot" && result.value.time !== undefined) {
      makeIssue(
        issues,
        `${path}/time`,
        "invalid_format",
        "Timecodes are only valid for video captures.",
      );
    }
    if (result.value.type === "pin") {
      if (pins.has(result.value.number)) {
        makeIssue(issues, `${path}/number`, "invalid_format", "Pin numbers must be unique.");
      }
      pins.add(result.value.number);
    }
    const note = result.value.note;
    if (typeof note === "string" && note.length > MAX_NOTE_LENGTH) {
      makeIssue(issues, `${path}/note`, "too_long", `Note must be at most ${MAX_NOTE_LENGTH} characters.`);
    }
  }
}

function validateLastErrorInto(
  value: unknown,
  issues: CaptureDraftIssue[],
): void {
  if (value === null) return;
  const path = "/last_error";
  if (!isRecord(value)) {
    makeIssue(issues, path, "invalid_format", "last_error must be an object or null.");
    return;
  }
  rejectUnknown(value, ["code", "message", "status", "retryable"], path, issues);
  if (typeof value.code !== "string" || value.code.length === 0 || value.code.length > 64) {
    makeIssue(issues, `${path}/code`, "invalid_format", "Error code must be 1..=64 characters.");
  }
  if (
    typeof value.message !== "string" ||
    value.message.length > MAX_DRAFT_ERROR_MESSAGE_LENGTH
  ) {
    makeIssue(
      issues,
      `${path}/message`,
      "too_long",
      `Error message must be at most ${MAX_DRAFT_ERROR_MESSAGE_LENGTH} characters.`,
    );
  }
  if (value.status !== null && !isPositiveInt(value.status)) {
    makeIssue(issues, `${path}/status`, "invalid_format", "Error status must be a positive integer or null.");
  }
  if (typeof value.retryable !== "boolean") {
    makeIssue(issues, `${path}/retryable`, "invalid_format", "Error retryable must be a boolean.");
  }
}

function validateReceiptInto(
  value: unknown,
  issues: CaptureDraftIssue[],
): void {
  if (value === null) return;
  const path = "/receipt";
  if (!isRecord(value)) {
    makeIssue(issues, path, "invalid_format", "receipt must be an object or null.");
    return;
  }
  rejectUnknown(value, ["capture_id", "round_id", "round_number", "submitted_at"], path, issues);
  if (!isUuidV7(value.capture_id)) {
    makeIssue(issues, `${path}/capture_id`, "invalid_format", "capture_id must be a UUIDv7.");
  }
  if (!isUuidV7(value.round_id)) {
    makeIssue(issues, `${path}/round_id`, "invalid_format", "round_id must be a UUIDv7.");
  }
  if (value.round_number !== null && !isPositiveInt(value.round_number)) {
    makeIssue(
      issues,
      `${path}/round_number`,
      "out_of_range",
      "round_number must be a positive integer or null.",
    );
  }
  if (value.submitted_at !== null && !isValidRfc3339Ms(value.submitted_at)) {
    makeIssue(
      issues,
      `${path}/submitted_at`,
      "invalid_format",
      "submitted_at must be an RFC 3339 UTC timestamp with milliseconds or null.",
    );
  }
}

/** Strict validation of a desktop capture draft (schema version 1). */
export function validateDesktopDraft(input: unknown): CaptureDraftValidation {
  const issues: CaptureDraftIssue[] = [];
  if (!isRecord(input)) {
    makeIssue(issues, "", "invalid_format", "Draft must be an object.");
    return { ok: false, issues };
  }
  rejectUnknown(input, DRAFT_KEYS, "", issues);
  if (input.schema_version !== DESKTOP_DRAFT_SCHEMA_VERSION) {
    makeIssue(issues, "/schema_version", "invalid_enum", "Draft schema_version must be 1.");
  }
  if (!isUuidV7(input.draft_id)) {
    makeIssue(issues, "/draft_id", "invalid_format", "draft_id must be a canonical UUIDv7.");
  }
  if (!isValidRfc3339Ms(input.created_at)) {
    makeIssue(issues, "/created_at", "invalid_format", "created_at must be an RFC 3339 UTC timestamp with milliseconds.");
  }
  if (!isValidRfc3339Ms(input.updated_at)) {
    makeIssue(issues, "/updated_at", "invalid_format", "updated_at must be an RFC 3339 UTC timestamp with milliseconds.");
  }
  let kind: DesktopDraftKind | null = null;
  if (input.kind !== "screenshot" && input.kind !== "video") {
    makeIssue(issues, "/kind", "invalid_enum", "kind must be screenshot or video.");
  } else {
    kind = input.kind;
  }
  if (input.source !== "desktop") {
    makeIssue(issues, "/source", "invalid_enum", "source must be desktop.");
  }
  if (input.project_id !== null && !isUuidV7(input.project_id)) {
    makeIssue(issues, "/project_id", "invalid_format", "project_id must be a UUIDv7 or null.");
  }
  if (input.task_id !== null && !isUuidV7(input.task_id)) {
    makeIssue(issues, "/task_id", "invalid_format", "task_id must be a UUIDv7 or null.");
  }
  if (typeof input.url !== "string" || input.url.length > MAX_URL_LENGTH) {
    makeIssue(issues, "/url", "too_long", `url must be a string of at most ${MAX_URL_LENGTH} characters.`);
  }
  if (
    typeof input.page_title !== "string" ||
    input.page_title.length > MAX_PAGE_TITLE_LENGTH
  ) {
    makeIssue(
      issues,
      "/page_title",
      "too_long",
      `page_title must be a string of at most ${MAX_PAGE_TITLE_LENGTH} characters.`,
    );
  }
  validateViewportInto(input.viewport, "/viewport", issues);
  validateMediaInto(input.media, kind, issues);
  const durationMs =
    isRecord(input.media) && typeof input.media.duration_ms === "number"
      ? input.media.duration_ms
      : null;
  validateAnnotationsInto(input.annotations, kind, durationMs, issues);
  if (typeof input.summary !== "string" || input.summary.length > MAX_SUMMARY_LENGTH) {
    makeIssue(
      issues,
      "/summary",
      "too_long",
      `summary must be a string of at most ${MAX_SUMMARY_LENGTH} characters.`,
    );
  }
  if (input.capture_mode !== "screen" && input.capture_mode !== "window" && input.capture_mode !== "region") {
    makeIssue(issues, "/capture_mode", "invalid_enum", "capture_mode must be screen, window or region.");
  }
  if (
    input.capture_source_id !== null &&
    (typeof input.capture_source_id !== "string" || input.capture_source_id.length > 200)
  ) {
    makeIssue(issues, "/capture_source_id", "invalid_format", "capture_source_id must be a bounded string or null.");
  }
  if (
    typeof input.capture_source_name !== "string" ||
    input.capture_source_name.length > MAX_CAPTURE_SOURCE_NAME_LENGTH
  ) {
    makeIssue(
      issues,
      "/capture_source_name",
      "too_long",
      `capture_source_name must be at most ${MAX_CAPTURE_SOURCE_NAME_LENGTH} characters.`,
    );
  }
  if (typeof input.media_data_url !== "string" || input.media_data_url.length === 0) {
    makeIssue(issues, "/media_data_url", "required", "media_data_url is required.");
  } else {
    const parsed = parseMediaDataUrl(input.media_data_url);
    if (!parsed) {
      makeIssue(issues, "/media_data_url", "invalid_format", "media_data_url must be a base64 media data URL.");
    } else if (kind === "screenshot") {
      if (!PNG_DATA_URL_PATTERN.test(input.media_data_url)) {
        makeIssue(issues, "/media_data_url", "invalid_format", "Screenshot media_data_url must be a PNG data URL.");
      }
    } else if (kind === "video" && !VIDEO_DATA_URL_PATTERN.test(input.media_data_url)) {
      makeIssue(issues, "/media_data_url", "invalid_format", "Video media_data_url must be a WebM or MP4 data URL.");
    }
    if (parsed && isRecord(input.media)) {
      if (parsed.mime !== input.media.mime) {
        makeIssue(issues, "/media_data_url", "invalid_format", "media_data_url MIME must match draft media.mime.");
      }
      if (typeof input.media.size_bytes === "number" && parsed.decodedBytes !== input.media.size_bytes) {
        makeIssue(issues, "/media_data_url", "invalid_format", "media_data_url size must match draft media.size_bytes.");
      }
    }
  }
  if (input.trace_json !== null) {
    if (typeof input.trace_json !== "string") {
      makeIssue(issues, "/trace_json", "invalid_format", "trace_json must be a JSON string or null.");
    } else if (input.trace_json.length > MAX_TRACE_BYTES) {
      makeIssue(issues, "/trace_json", "too_long", "trace_json exceeds the 5 MiB trace cap.");
    } else {
      try {
        const parsedTrace: unknown = JSON.parse(input.trace_json);
        if (!isRecord(parsedTrace)) {
          makeIssue(issues, "/trace_json", "invalid_format", "trace_json must be a JSON object.");
        }
      } catch {
        makeIssue(issues, "/trace_json", "invalid_format", "trace_json must be valid JSON.");
      }
    }
  }
  if (
    typeof input.upload_state !== "string" ||
    !(UPLOAD_STATES as readonly string[]).includes(input.upload_state)
  ) {
    makeIssue(issues, "/upload_state", "invalid_enum", "Unknown upload_state.");
  }
  if (
    typeof input.idempotency_key !== "string" ||
    !PRINTABLE_KEY_PATTERN.test(input.idempotency_key)
  ) {
    makeIssue(
      issues,
      "/idempotency_key",
      "invalid_format",
      "idempotency_key must be 1..=200 printable characters.",
    );
  }
  if (
    typeof input.retry_count !== "number" ||
    !Number.isInteger(input.retry_count) ||
    input.retry_count < 0 ||
    input.retry_count > MAX_DRAFT_RETRY_COUNT
  ) {
    makeIssue(issues, "/retry_count", "out_of_range", "retry_count must be an integer between 0 and 100.");
  }
  if (input.next_attempt_at !== null && !isValidRfc3339Ms(input.next_attempt_at)) {
    makeIssue(
      issues,
      "/next_attempt_at",
      "invalid_format",
      "next_attempt_at must be an RFC 3339 UTC timestamp with milliseconds or null.",
    );
  }
  validateLastErrorInto(input.last_error, issues);
  validateReceiptInto(input.receipt, issues);
  if ((input.upload_state === "uploaded") !== (input.receipt !== null)) {
    makeIssue(issues, "/receipt", "invalid_format", "Only an uploaded draft must have a receipt.");
  }
  if (issues.length > 0) return { ok: false, issues };
  return { ok: true, value: input as unknown as DesktopCaptureDraft };
}

export function assertValidDesktopDraft(input: unknown): DesktopCaptureDraft {
  const result = validateDesktopDraft(input);
  if (!result.ok) {
    const first = result.issues[0];
    throw new CaptureDraftValidationError(result.issues.length > 0 ? result.issues : [
      { path: "", code: "invalid_format", message: first?.message ?? "Invalid desktop draft." },
    ]);
  }
  return result.value;
}

export interface CreateDraftOptions {
  now: Date;
  draftId?: string;
  projectId?: string | null;
  taskId?: string | null;
}

function assertProjectTaskIds(projectId: string | null | undefined, taskId: string | null | undefined): void {
  if (projectId !== undefined && projectId !== null && !isUuidV7(projectId)) {
    throw new CaptureDraftValidationError([
      { path: "/project_id", code: "invalid_format", message: "project_id must be a UUIDv7 or null." },
    ]);
  }
  if (taskId !== undefined && taskId !== null && !isUuidV7(taskId)) {
    throw new CaptureDraftValidationError([
      { path: "/task_id", code: "invalid_format", message: "task_id must be a UUIDv7 or null." },
    ]);
  }
}

function draftBase(options: CreateDraftOptions): { draftId: string; created: string } {
  const nowMs = options.now.getTime();
  const draftId = options.draftId ?? newUuidV7(nowMs);
  if (!isUuidV7(draftId)) {
    throw new CaptureDraftValidationError([
      { path: "/draft_id", code: "invalid_format", message: "draftId must be a canonical UUIDv7." },
    ]);
  }
  return { draftId, created: options.now.toISOString() };
}

/** Builds a validated local draft from a frozen screenshot snapshot. */
export function createScreenshotDraft(
  snapshot: CaptureSnapshot,
  options: CreateDraftOptions,
): DesktopCaptureDraft {
  assertProjectTaskIds(options.projectId ?? null, options.taskId ?? null);
  if (snapshot.mime !== "image/png" || !PNG_DATA_URL_PATTERN.test(snapshot.image_data_url)) {
    throw new CaptureDraftValidationError([
      { path: "/media_data_url", code: "invalid_format", message: "Snapshot must be a PNG data URL." },
    ]);
  }
  const parsed = parseMediaDataUrl(snapshot.image_data_url);
  if (!parsed) {
    throw new CaptureDraftValidationError([
      { path: "/media_data_url", code: "invalid_format", message: "Snapshot PNG data URL is invalid." },
    ]);
  }
  if (parsed.decodedBytes > MAX_IMAGE_BYTES) {
    throw new CaptureDraftValidationError([
      { path: "/media_data_url", code: "out_of_range", message: "Screenshot exceeds the 25 MiB cap." },
    ]);
  }
  if (snapshot.size_bytes !== parsed.decodedBytes) {
    throw new CaptureDraftValidationError([
      {
        path: "/media/size_bytes",
        code: "invalid_format",
        message: "Snapshot size_bytes must match the PNG payload.",
      },
    ]);
  }
  const { draftId, created } = draftBase(options);
  const scale = snapshot.scale_factor > 0 ? snapshot.scale_factor : 1;
  const draft: DesktopCaptureDraft = {
    schema_version: DESKTOP_DRAFT_SCHEMA_VERSION,
    draft_id: draftId,
    created_at: created,
    updated_at: created,
    kind: "screenshot",
    source: "desktop",
    project_id: options.projectId ?? null,
    task_id: options.taskId ?? null,
    url: "",
    page_title: truncateText(snapshot.source_name, MAX_PAGE_TITLE_LENGTH),
    viewport: {
      width: snapshot.logical_width,
      height: snapshot.logical_height,
      device_scale_factor: scale,
      scroll_x: 0,
      scroll_y: 0,
    },
    media: {
      mime: "image/png",
      size_bytes: parsed.decodedBytes,
      width: snapshot.width,
      height: snapshot.height,
      duration_ms: null,
      fps: null,
      frame_count: null,
    },
    annotations: [],
    summary: "",
    capture_mode: snapshot.mode,
    capture_source_id: snapshot.source_id,
    capture_source_name: truncateText(snapshot.source_name, MAX_CAPTURE_SOURCE_NAME_LENGTH),
    media_data_url: snapshot.image_data_url,
    trace_json: null,
    upload_state: "local",
    idempotency_key: defaultIdempotencyKey(draftId),
    retry_count: 0,
    next_attempt_at: null,
    last_error: null,
    receipt: null,
  };
  assertValidDesktopDraft(draft);
  return assertValidDesktopDraft(redactDesktopDraft(draft));
}

/** Builds a validated local draft from a bounded video recording result. */
export function createVideoDraft(
  video: CaptureVideoResult,
  source: { mode: CaptureMode; source_id: string | null; source_name: string },
  options: CreateDraftOptions,
): DesktopCaptureDraft {
  assertProjectTaskIds(options.projectId ?? null, options.taskId ?? null);
  if (video.mime !== "video/webm" && video.mime !== "video/mp4") {
    throw new CaptureDraftValidationError([
      { path: "/media/mime", code: "invalid_enum", message: "Video must be WebM or MP4." },
    ]);
  }
  const parsed = parseMediaDataUrl(video.media_data_url);
  if (!parsed || !VIDEO_DATA_URL_PATTERN.test(video.media_data_url) || parsed.mime !== video.mime) {
    throw new CaptureDraftValidationError([
      { path: "/media_data_url", code: "invalid_format", message: "Video media data URL is invalid." },
    ]);
  }
  if (parsed.decodedBytes > MAX_VIDEO_BYTES) {
    throw new CaptureDraftValidationError([
      { path: "/media_data_url", code: "out_of_range", message: "Video exceeds the 500 MiB cap." },
    ]);
  }
  const { draftId, created } = draftBase(options);
  const draft: DesktopCaptureDraft = {
    schema_version: DESKTOP_DRAFT_SCHEMA_VERSION,
    draft_id: draftId,
    created_at: created,
    updated_at: created,
    kind: "video",
    source: "desktop",
    project_id: options.projectId ?? null,
    task_id: options.taskId ?? null,
    url: "",
    page_title: truncateText(source.source_name, MAX_PAGE_TITLE_LENGTH),
    viewport: {
      width: video.width,
      height: video.height,
      device_scale_factor: 1,
      scroll_x: 0,
      scroll_y: 0,
    },
    media: {
      mime: video.mime,
      size_bytes: parsed.decodedBytes,
      width: video.width,
      height: video.height,
      duration_ms: video.duration_ms,
      fps: video.fps,
      frame_count: video.frame_count,
    },
    annotations: [],
    summary: "",
    capture_mode: source.mode,
    capture_source_id: source.source_id,
    capture_source_name: truncateText(source.source_name, MAX_CAPTURE_SOURCE_NAME_LENGTH),
    media_data_url: video.media_data_url,
    trace_json: null,
    upload_state: "local",
    idempotency_key: defaultIdempotencyKey(draftId),
    retry_count: 0,
    next_attempt_at: null,
    last_error: null,
    receipt: null,
  };
  return assertValidDesktopDraft(redactDesktopDraft(draft));
}

export interface DraftEditPatch {
  annotations?: Annotation[];
  summary?: string;
  project_id?: string | null;
  task_id?: string | null;
  trace_json?: string | null;
}

/**
 * A server may already have accepted an in-flight capture. Give any edits a new
 * local draft id and idempotency key, keeping the receipt with the original.
 * Editing a queued/failed draft returns it to local state so it must be submitted again.
 */
export function applyDraftEdits(
  draft: DesktopCaptureDraft,
  patch: DraftEditPatch,
  now: Date,
  newId: () => string = () => newUuidV7(now.getTime()),
): { draft: DesktopCaptureDraft; forked: boolean } {
  assertValidDesktopDraft(draft);
  assertProjectTaskIds(patch.project_id, patch.task_id);
  const forked = draft.upload_state === "uploaded" || draft.upload_state === "uploading";
  const nowText = now.toISOString();
  const base: DesktopCaptureDraft = forked
    ? {
        ...draft,
        draft_id: newId(),
        created_at: nowText,
        upload_state: "local",
        idempotency_key: "",
        retry_count: 0,
        next_attempt_at: null,
        last_error: null,
        receipt: null,
      }
    : {
        ...draft,
        upload_state: "local",
        retry_count: 0,
        next_attempt_at: null,
        last_error: null,
      };
  const nextDraftId = base.draft_id;
  const next: DesktopCaptureDraft = {
    ...base,
    updated_at: nowText,
    annotations: patch.annotations ? patch.annotations.map((item) => ({ ...item })) : base.annotations,
    summary: patch.summary !== undefined ? truncateText(patch.summary, MAX_SUMMARY_LENGTH) : base.summary,
    project_id: patch.project_id !== undefined ? patch.project_id : base.project_id,
    task_id: patch.task_id !== undefined ? patch.task_id : base.task_id,
    trace_json: patch.trace_json !== undefined ? patch.trace_json : base.trace_json,
    idempotency_key:
      forked || !base.idempotency_key ? defaultIdempotencyKey(nextDraftId) : base.idempotency_key,
  };
  const validated = assertValidDesktopDraft(redactDesktopDraft(next));
  return { draft: validated, forked };
}

function normalizeTraceJson(traceJson: string | null): string | null {
  if (traceJson === null) return null;
  if (typeof traceJson !== "string") {
    throw new CaptureDraftValidationError([
      { path: "/trace_json", code: "invalid_format", message: "trace_json must be a JSON string or null." },
    ]);
  }
  if (traceJson.length > MAX_TRACE_BYTES) {
    throw new CaptureDraftValidationError([
      { path: "/trace_json", code: "too_long", message: "trace_json exceeds the 5 MiB cap." },
    ]);
  }
  const redacted = redactTraceJson(traceJson);
  if (redacted === null) {
    throw new CaptureDraftValidationError([
      { path: "/trace_json", code: "invalid_format", message: "trace_json must be a JSON object." },
    ]);
  }
  return redacted;
}

export interface UploadMetadataOptions {
  taskId?: string | null;
  roundKind?: "intake" | "revision";
  sourceClient?: string;
}

/**
 * Builds the strict P5-02 `CaptureUploadMetadata` JSON part from a redacted draft. Local-only
 * fields (draft id, media data URL, queue state, receipt, idempotency key) are never included.
 */
export function draftToUploadMetadata(
  draft: DesktopCaptureDraft,
  options: UploadMetadataOptions = {},
): CaptureUploadMetadata {
  const redacted = assertValidDesktopDraft(redactDesktopDraft(draft));
  const taskId = options.taskId !== undefined ? options.taskId : redacted.task_id;
  assertProjectTaskIds(redacted.project_id, taskId);
  const metadata: CaptureUploadMetadata = {
    schema_version: 1,
    kind: redacted.kind,
    source: "desktop",
    viewport: { ...redacted.viewport },
    media: {
      width: redacted.media.width,
      height: redacted.media.height,
      ...(redacted.media.duration_ms !== null ? { duration_ms: redacted.media.duration_ms } : {}),
      ...(redacted.media.fps !== null ? { fps: redacted.media.fps } : {}),
      ...(redacted.media.frame_count !== null ? { frame_count: redacted.media.frame_count } : {}),
    },
    annotations: redacted.annotations.map((annotation) => ({ ...annotation })),
  };
  if (redacted.url !== "") metadata.url = redacted.url;
  if (redacted.page_title !== "") metadata.page_title = redacted.page_title;
  if (redacted.summary !== "") metadata.summary = redacted.summary;
  if (taskId) metadata.task_id = taskId;
  if (options.roundKind) metadata.round_kind = options.roundKind;
  metadata.source_client = options.sourceClient ?? "desktop";
  return metadata;
}

export interface UploadParts {
  metadata: CaptureUploadMetadata;
  media: { mime: string; base64: string; filename: string };
  trace?: { mime: "application/json"; base64: string; filename: string };
}

/** Extracts validated multipart parts for a draft (metadata JSON, media, optional trace). */
export function buildUploadParts(
  draft: DesktopCaptureDraft,
  options: UploadMetadataOptions = {},
): UploadParts {
  const redacted = assertValidDesktopDraft(redactDesktopDraft(draft));
  const metadata = draftToUploadMetadata(redacted, options);
  const media = parseMediaDataUrl(redacted.media_data_url);
  if (!media) {
    throw new CaptureDraftValidationError([
      { path: "/media_data_url", code: "invalid_format", message: "Draft media data URL is invalid." },
    ]);
  }
  if (media.mime !== redacted.media.mime || media.decodedBytes !== redacted.media.size_bytes) {
    throw new CaptureDraftValidationError([
      { path: "/media_data_url", code: "invalid_format", message: "Draft media metadata mismatch." },
    ]);
  }
  const extension = media.mime === "image/png" ? "png" : media.mime === "video/webm" ? "webm" : "mp4";
  const parts: UploadParts = {
    metadata,
    media: {
      mime: media.mime,
      base64: media.base64,
      filename: `capture.${extension}`,
    },
  };
  if (redacted.trace_json !== null) {
    const trace = normalizeTraceJson(redacted.trace_json);
    if (trace === null) {
      throw new CaptureDraftValidationError([
        { path: "/trace_json", code: "invalid_format", message: "Trace JSON is invalid." },
      ]);
    }
    const bytes = new TextEncoder().encode(trace);
    if (bytes.length > MAX_TRACE_BYTES) {
      throw new CaptureDraftValidationError([
        { path: "/trace_json", code: "too_long", message: "trace_json exceeds the 5 MiB cap." },
      ]);
    }
    parts.trace = {
      mime: "application/json",
      base64: bytesToBase64(bytes),
      filename: "trace.json",
    };
  }
  return parts;
}

/** UTF-8 bytes -> base64 (no Buffer dependency; works in WebView and jsdom). */
export function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let offset = 0; offset < bytes.length; offset += chunk) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + chunk));
  }
  return btoa(binary);
}

export function draftToEvidence(draft: DesktopCaptureDraft): DesktopDraftEvidence {
  const redacted = assertValidDesktopDraft(redactDesktopDraft(draft));
  return {
    schema_version: 1,
    draft_id: redacted.draft_id,
    created_at: redacted.created_at,
    updated_at: redacted.updated_at,
    kind: redacted.kind,
    source: "desktop",
    project_id: redacted.project_id,
    task_id: redacted.task_id,
    url: redacted.url,
    page_title: redacted.page_title,
    viewport: { ...redacted.viewport },
    media: { ...redacted.media },
    annotations: redacted.annotations.map((annotation) => ({ ...annotation })),
    summary: redacted.summary,
    capture_mode: redacted.capture_mode,
    capture_source_id: redacted.capture_source_id,
    capture_source_name: redacted.capture_source_name,
    media_data_url: redacted.media_data_url,
    trace_json: redacted.trace_json,
  };
}

/** Rehydrates an evidence record into a local draft (queue state reset to local). */
export function evidenceToDraft(
  evidence: DesktopDraftEvidence,
  now: Date,
): DesktopCaptureDraft {
  const redacted = redactDesktopDraft({
    ...evidence,
    upload_state: "local" as const,
    idempotency_key: defaultIdempotencyKey(evidence.draft_id),
    retry_count: 0,
    next_attempt_at: null,
    last_error: null,
    receipt: null,
  });
  return assertValidDesktopDraft(redacted);
}

export function stableDraftStringify(value: unknown): string {
  return stableStringify(value, { pretty: true });
}

export function makeStoredError(error: {
  code: string;
  message: string;
  status?: number | null;
  retryable?: boolean;
}): CaptureDraftError {
  return {
    code: truncateText(error.code, 64),
    message: truncateText(error.message, MAX_DRAFT_ERROR_MESSAGE_LENGTH),
    status: typeof error.status === "number" ? error.status : null,
    retryable: Boolean(error.retryable),
  };
}

export function draftTitle(draft: DesktopCaptureDraft): string {
  const title = draft.page_title.trim();
  return title.length > 0 ? title : "";
}

export function regionToPercent(region: NormalizedRegion): { width: number; height: number } {
  return {
    width: Math.round(region.width * 100),
    height: Math.round(region.height * 100),
  };
}

export function annotationPointEquals(a: Point, b: Point): boolean {
  return a.x === b.x && a.y === b.y;
}

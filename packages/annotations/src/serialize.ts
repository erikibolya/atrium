/**
 * Deterministic serialization, parsing and versioning helpers for schema v1.
 * JSON keys are sorted recursively (stable across runtimes) for reproducible offline exports
 * and content hashing; arrays keep their order.
 */
import { CAPTURE_SCHEMA_VERSION } from "./constants.js";
import type {
  ActorRef,
  Annotation,
  AnnotationBase,
  CaptureDraft,
  VisualCapture,
  VisualRound,
} from "./types.js";
import {
  CaptureValidationError,
  assertValidCapture,
  assertValidDraft,
  assertValidRound,
  migrateCapture,
} from "./validation.js";

function canonicalize(value: unknown): unknown {
  if (Array.isArray(value)) {
    return value.map((item) => canonicalize(item === undefined ? null : item));
  }
  if (value !== null && typeof value === "object") {
    const source = value as Record<string, unknown>;
    const sorted: Record<string, unknown> = {};
    for (const key of Object.keys(source).sort()) {
      const item = source[key];
      if (item === undefined) continue;
      sorted[key] = canonicalize(item);
    }
    return sorted;
  }
  return value;
}

/** Deterministic JSON string with recursively sorted object keys. */
export function stableStringify(value: unknown, options: { pretty?: boolean } = {}): string {
  const result = JSON.stringify(canonicalize(value), null, options.pretty ? 2 : undefined);
  if (result === undefined) throw new TypeError("Value is not JSON-serializable.");
  return result;
}

/** Validate and serialize a VisualCapture with stable key ordering. */
export function serializeCapture(
  capture: VisualCapture,
  options: { pretty?: boolean } = {},
): string {
  return stableStringify(assertValidCapture(capture), options);
}

/** Validate and serialize a VisualRound with stable key ordering. */
export function serializeRound(round: VisualRound, options: { pretty?: boolean } = {}): string {
  return stableStringify(assertValidRound(round), options);
}

/** Validate and serialize a client-local CaptureDraft with stable key ordering. */
export function serializeDraft(draft: CaptureDraft, options: { pretty?: boolean } = {}): string {
  return stableStringify(assertValidDraft(draft), options);
}

function parseJson(json: string, label: string): unknown {
  if (typeof json !== "string") throw new TypeError(`${label} JSON must be a string.`);
  try {
    return JSON.parse(json) as unknown;
  } catch {
    throw new CaptureValidationError([
      {
        location: "body",
        path: "",
        code: "invalid_format",
        message: `${label} JSON is not valid JSON.`,
      },
    ]);
  }
}

/** Parse a capture JSON string, check schema_version and validate. */
export function parseCapture(json: string): VisualCapture {
  return migrateCapture(parseJson(json, "Capture"));
}

/** Parse a round JSON string and validate. */
export function parseRound(json: string): VisualRound {
  return assertValidRound(parseJson(json, "Round"));
}

/** Parse a draft JSON string and validate. */
export function parseDraft(json: string): CaptureDraft {
  return assertValidDraft(parseJson(json, "Draft"));
}

export interface MaterializeCaptureOptions {
  project_id: string;
  round_id: string;
  artifact_id: string;
  sha256: string;
  created_by: ActorRef;
  /** Defaults to the draft_id (server replaces temporary client IDs on upload). */
  id?: string;
  task_id?: string | null;
  run_id?: string | null;
  created_at?: string;
  summary?: string;
}

/**
 * Materialize the wire VisualCapture for an offline draft once the uploaded media artifact has an
 * `artifact_id` and `sha256`. The local `image_data_url` never enters the wire capture.
 */
export function draftToCapture(
  draft: CaptureDraft,
  options: MaterializeCaptureOptions,
): VisualCapture {
  const validDraft = assertValidDraft(draft);
  const capture: VisualCapture = {
    schema_version: CAPTURE_SCHEMA_VERSION,
    id: options.id ?? validDraft.draft_id,
    project_id: options.project_id,
    task_id: options.task_id === undefined ? validDraft.task_id : options.task_id,
    run_id: options.run_id ?? null,
    round_id: options.round_id,
    kind: validDraft.kind,
    source: validDraft.source,
    created_at: options.created_at ?? validDraft.created_at,
    created_by: options.created_by,
    url: validDraft.url,
    page_title: validDraft.page_title,
    viewport: { ...validDraft.viewport },
    media: {
      artifact_id: options.artifact_id,
      sha256: options.sha256,
      mime: validDraft.media.mime,
      size_bytes: validDraft.media.size_bytes,
      width: validDraft.media.width,
      height: validDraft.media.height,
      duration_ms: null,
      fps: null,
      frame_count: null,
    },
    annotations: validDraft.annotations.map((annotation) => cloneAnnotation(annotation)),
    trace_artifact_id: null,
  };
  const summary = options.summary ?? validDraft.summary;
  if (summary !== "") capture.summary = summary;
  return assertValidCapture(capture);
}

function cloneAnnotation(annotation: Annotation): Annotation {
  const base: AnnotationBase = { id: annotation.id, style: { ...annotation.style } };
  if (annotation.time) {
    base.time =
      "at_ms" in annotation.time
        ? { at_ms: annotation.time.at_ms }
        : { start_ms: annotation.time.start_ms, end_ms: annotation.time.end_ms };
  }
  if (annotation.note !== undefined) base.note = annotation.note;
  if (annotation.author) base.author = { ...annotation.author };
  if (annotation.created_at !== undefined) base.created_at = annotation.created_at;
  switch (annotation.type) {
    case "rectangle":
      return {
        ...base,
        type: "rectangle",
        x: annotation.x,
        y: annotation.y,
        width: annotation.width,
        height: annotation.height,
      };
    case "ellipse":
      return {
        ...base,
        type: "ellipse",
        x: annotation.x,
        y: annotation.y,
        width: annotation.width,
        height: annotation.height,
      };
    case "arrow":
      return {
        ...base,
        type: "arrow",
        from: { x: annotation.from.x, y: annotation.from.y },
        to: { x: annotation.to.x, y: annotation.to.y },
      };
    case "freehand":
      return {
        ...base,
        type: "freehand",
        points: annotation.points.map((p) => ({ x: p.x, y: p.y })),
        closed: annotation.closed,
      };
    case "pin":
      return { ...base, type: "pin", x: annotation.x, y: annotation.y, number: annotation.number };
  }
}

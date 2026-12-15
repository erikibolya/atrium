/**
 * Pure draft/annotation operations shared by background routing, overlay and side panel.
 * All coordinates/validation go through @atrium/annotations schema v1 (docs/CONTRACTS.md §8).
 */
import {
  CaptureValidationError,
  DRAFT_SCHEMA_VERSION,
  MAX_PAGE_TITLE_LENGTH,
  MAX_URL_LENGTH,
  assertValidDraft,
  clampPoint,
  dragRect,
  newUuidV7,
  nextPinNumber,
  validateAnnotation,
  type Annotation,
  type AnnotationStyle,
  type CaptureDraft,
  type DraftMedia,
  type Point,
  type ValidationIssue,
  type Viewport,
} from "@atrium/annotations";

/** Default stroke_width fraction of min(media.width, media.height) (~3px on a 900px-tall page). */
export const DEFAULT_STROKE_WIDTH = 0.003;
export const DEFAULT_OPACITY = 1;

export class NotFoundError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "NotFoundError";
  }
}

function truncate(value: string, maxLength: number): string {
  return value.length > maxLength ? value.slice(0, maxLength) : value;
}

function nowInfo(now?: Date | string): { iso: string; ms: number } {
  if (now instanceof Date) return { iso: now.toISOString(), ms: now.getTime() };
  if (typeof now === "string") {
    const ms = Date.parse(now);
    return { iso: now, ms: Number.isFinite(ms) ? ms : Date.now() };
  }
  const date = new Date();
  return { iso: date.toISOString(), ms: date.getTime() };
}

function invalidIssue(path: string, code: ValidationIssue["code"], message: string): CaptureValidationError {
  return new CaptureValidationError([{ location: "body", path, code, message }]);
}

export interface CreateDraftInput {
  viewport: Viewport;
  media: DraftMedia;
  url: string;
  page_title: string;
  image_data_url: string;
  now?: Date | string;
  draftId?: string;
  project_id?: string | null;
  task_id?: string | null;
}

/**
 * Build a validated offline draft from a fresh screenshot. Large tab titles/URLs are truncated
 * to schema caps; image data URL and dimensions are validated by the schema.
 */
export function createDraftFromCapture(input: CreateDraftInput): CaptureDraft {
  const time = nowInfo(input.now);
  const draft: CaptureDraft = {
    schema_version: DRAFT_SCHEMA_VERSION,
    draft_id: input.draftId ?? newUuidV7(time.ms),
    created_at: time.iso,
    updated_at: time.iso,
    kind: "screenshot",
    source: "extension",
    project_id: input.project_id ?? null,
    task_id: input.task_id ?? null,
    url: truncate(String(input.url ?? ""), MAX_URL_LENGTH),
    page_title: truncate(String(input.page_title ?? ""), MAX_PAGE_TITLE_LENGTH),
    viewport: { ...input.viewport },
    media: { ...input.media },
    annotations: [],
    summary: "",
    image_data_url: input.image_data_url,
    upload_state: "local",
  };
  return assertValidDraft(draft);
}

export type DrawShapeInput =
  | { type: "rectangle"; start: Point; end: Point }
  | { type: "ellipse"; start: Point; end: Point }
  | { type: "arrow"; from: Point; to: Point }
  | { type: "freehand"; points: readonly Point[]; closed?: boolean }
  | { type: "pin"; point: Point };

export interface DrawOptions {
  /** Resolved from a theme token by the caller (e.g. --atrium-annotation-red). */
  color: string;
  stroke_width?: number;
  opacity?: number;
  note?: string;
  id?: string;
}

/**
 * Create one schema-valid annotation from overlay drawing input. Coordinates are clamped to
 * [0,1] (pointer drag behavior); zero-size shapes and too-short freehand strokes are rejected.
 * Pin numbers are assigned as max(existing)+1 and stay stable across reorder/delete.
 */
export function createAnnotationForDraft(
  draft: Pick<CaptureDraft, "annotations" | "kind">,
  shape: DrawShapeInput,
  options: DrawOptions,
): Annotation {
  const style: AnnotationStyle = {
    color: options.color,
    stroke_width: options.stroke_width ?? DEFAULT_STROKE_WIDTH,
    opacity: options.opacity ?? DEFAULT_OPACITY,
  };
  const base = {
    id: options.id ?? newUuidV7(),
    style,
    ...(options.note !== undefined ? { note: options.note } : {}),
  };
  let candidate: unknown;
  switch (shape.type) {
    case "rectangle":
    case "ellipse": {
      const rect = dragRect(shape.start, shape.end);
      if (rect.width <= 0 || rect.height <= 0) {
        throw invalidIssue("/annotations", "invalid_coordinate", "Shape must have a non-zero width and height.");
      }
      candidate = { ...base, type: shape.type, ...rect };
      break;
    }
    case "arrow":
      candidate = baseArrow(base, clampPoint(shape.from), clampPoint(shape.to));
      break;
    case "freehand": {
      const points = shape.points.map(clampPoint);
      if (points.length < 2) {
        throw invalidIssue("/annotations", "out_of_range", "Freehand requires at least 2 points.");
      }
      candidate = { ...base, type: "freehand", points, closed: Boolean(shape.closed) };
      break;
    }
    case "pin": {
      const point = clampPoint(shape.point);
      candidate = {
        ...base,
        type: "pin",
        x: point.x,
        y: point.y,
        number: nextPinNumber(draft.annotations),
      };
      break;
    }
  }
  const result = validateAnnotation(candidate, { kind: draft.kind });
  if (!result.ok) throw new CaptureValidationError(result.issues);
  return result.value;
}

function baseArrow(
  base: { id: string; style: AnnotationStyle; note?: string },
  from: Point,
  to: Point,
): unknown {
  return { ...base, type: "arrow", from, to };
}

/** Append one annotation to a draft (validates the whole draft). */
export function addAnnotationToDraft(
  draft: CaptureDraft,
  annotation: Annotation,
  now?: Date | string,
): CaptureDraft {
  const validDraft = assertValidDraft(draft);
  if (validDraft.annotations.some((item) => item.id === annotation.id)) {
    throw invalidIssue("/annotations", "invalid_format", "Annotation id already exists in this draft.");
  }
  return assertValidDraft({
    ...validDraft,
    annotations: [...validDraft.annotations, annotation],
    updated_at: nowInfo(now).iso,
  });
}

/** Replace the full annotation list atomically (overlay drag/undo/redo/delete). */
export function replaceDraftAnnotations(
  draft: CaptureDraft,
  annotations: readonly Annotation[],
  now?: Date | string,
): CaptureDraft {
  if (!Array.isArray(annotations)) {
    throw invalidIssue("/annotations", "invalid_format", "Annotations must be an array.");
  }
  const validDraft = assertValidDraft(draft);
  return assertValidDraft({
    ...validDraft,
    annotations: annotations.map((annotation) => annotation),
    updated_at: nowInfo(now).iso,
  });
}

function patchNote(annotation: Annotation, note: string): Annotation {
  if (note === "") {
    const { note: _removed, ...rest } = annotation;
    return rest as Annotation;
  }
  return { ...annotation, note } as Annotation;
}

/** Set or clear (empty string removes) an annotation's side-panel note. */
export function updateAnnotationNote(
  draft: CaptureDraft,
  annotationId: string,
  note: string,
  now?: Date | string,
): CaptureDraft {
  const validDraft = assertValidDraft(draft);
  const index = validDraft.annotations.findIndex((annotation) => annotation.id === annotationId);
  if (index === -1) throw new NotFoundError("Annotation not found.");
  if (typeof note !== "string") {
    throw invalidIssue(`/annotations/${index}/note`, "invalid_format", "Note must be a plain-text string.");
  }
  const annotations = validDraft.annotations.map((annotation, i) =>
    i === index ? patchNote(annotation, note) : annotation,
  );
  return assertValidDraft({ ...validDraft, annotations, updated_at: nowInfo(now).iso });
}

/** Set the capture-level plain-text summary (max 4000, enforced by schema). */
export function setDraftSummary(
  draft: CaptureDraft,
  summary: string,
  now?: Date | string,
): CaptureDraft {
  const validDraft = assertValidDraft(draft);
  if (typeof summary !== "string") {
    throw invalidIssue("/summary", "invalid_format", "Summary must be a plain-text string.");
  }
  return assertValidDraft({ ...validDraft, summary, updated_at: nowInfo(now).iso });
}

/** Remove one annotation from a draft. */
export function removeAnnotationFromDraft(
  draft: CaptureDraft,
  annotationId: string,
  now?: Date | string,
): CaptureDraft {
  const validDraft = assertValidDraft(draft);
  if (!validDraft.annotations.some((annotation) => annotation.id === annotationId)) {
    throw new NotFoundError("Annotation not found.");
  }
  return assertValidDraft({
    ...validDraft,
    annotations: validDraft.annotations.filter((annotation) => annotation.id !== annotationId),
    updated_at: nowInfo(now).iso,
  });
}

/**
 * Provisional capture submission payload for the P5-02 visual API (multipart fields: `capture`
 * JSON + `image` PNG blob). Final route/schema is owned by P5-02; keep this in sync with
 * `schemas/openapi.json` once published. The local `image_data_url` is never included here.
 */
export interface CaptureSubmission {
  draft_id: string;
  kind: "screenshot";
  source: "extension";
  url: string;
  page_title: string;
  viewport: Viewport;
  media: DraftMedia;
  annotations: Annotation[];
  summary: string;
}

export function draftToSubmissionPayload(draft: CaptureDraft): CaptureSubmission {
  const validDraft = assertValidDraft(draft);
  return {
    draft_id: validDraft.draft_id,
    kind: validDraft.kind,
    source: validDraft.source,
    url: validDraft.url,
    page_title: validDraft.page_title,
    viewport: { ...validDraft.viewport },
    media: { ...validDraft.media },
    annotations: validDraft.annotations,
    summary: validDraft.summary,
  };
}

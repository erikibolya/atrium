/**
 * Strict validation for capture/annotation schema v1 (docs/CONTRACTS.md §8).
 * Issues use RFC 6901 JSON Pointer paths and deterministic (location, path, code) ordering.
 */
import {
  ACTOR_KINDS,
  ARTIFACT_KINDS,
  CAPTURE_KINDS,
  CAPTURE_SCHEMA_VERSION,
  CAPTURE_SOURCES,
  COORDINATE_EPSILON,
  DRAFT_SCHEMA_VERSION,
  DRAFT_UPLOAD_STATES,
  HEX_COLOR_PATTERN,
  MAX_ANNOTATIONS_PER_CAPTURE,
  MAX_AUTHOR_ID_LENGTH,
  MAX_FREEHAND_POINTS,
  MAX_LAST_ERROR_LENGTH,
  MAX_NOTE_LENGTH,
  MAX_PAGE_TITLE_LENGTH,
  MAX_ROUND_ARTIFACTS,
  MAX_STROKE_WIDTH,
  MAX_SUMMARY_LENGTH,
  MAX_URL_LENGTH,
  MIME_TYPE_PATTERN,
  RFC3339_MS_UTC_PATTERN,
  ROUND_KINDS,
  ROUND_SCHEMA_VERSION,
  SHA256_PATTERN,
  SHAPE_TYPES,
} from "./constants.js";
import { isUuidV7 } from "./ids.js";
import type {
  Annotation,
  CaptureDraft,
  CaptureKind,
  ValidationIssue,
  ValidationIssueCode,
  ValidationResult,
  VisualCapture,
  VisualRound,
} from "./types.js";

type AddIssue = (path: string, code: ValidationIssueCode, message: string) => void;

export interface AnnotationValidationOptions {
  kind?: CaptureKind;
  duration_ms?: number | null;
  path?: string;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function join(path: string, key: string | number): string {
  const escaped = String(key).replace(/~/g, "~0").replace(/\//g, "~1");
  return `${path}/${escaped}`;
}

function compareIssues(a: ValidationIssue, b: ValidationIssue): number {
  if (a.path !== b.path) return a.path < b.path ? -1 : 1;
  if (a.code !== b.code) return a.code < b.code ? -1 : 1;
  if (a.message !== b.message) return a.message < b.message ? -1 : 1;
  return 0;
}

function finalize<T>(value: unknown, issues: ValidationIssue[]): ValidationResult<T> {
  if (issues.length === 0) return { ok: true, value: value as T };
  issues.sort(compareIssues);
  return { ok: false, issues };
}

function rejectUnknown(
  obj: Record<string, unknown>,
  allowed: readonly string[],
  path: string,
  add: AddIssue,
): void {
  for (const key of Object.keys(obj)) {
    if (!allowed.includes(key)) add(join(path, key), "unknown_field", "Unknown field.");
  }
}

function validateRfc3339(value: unknown, path: string, add: AddIssue): void {
  if (typeof value !== "string") {
    add(path, "invalid_format", "Must be an RFC 3339 UTC timestamp with millisecond precision.");
    return;
  }
  if (!RFC3339_MS_UTC_PATTERN.test(value)) {
    add(path, "invalid_format", "Must be an RFC 3339 UTC timestamp with millisecond precision.");
    return;
  }
  const parsed = Date.parse(value);
  if (!Number.isFinite(parsed) || new Date(parsed).toISOString() !== value) {
    add(path, "invalid_format", "Must be a valid calendar timestamp.");
  }
}

function validateUuidField(
  obj: Record<string, unknown>,
  key: string,
  path: string,
  nullable: boolean,
  add: AddIssue,
): void {
  const fieldPath = join(path, key);
  const value = obj[key];
  if (value === undefined) {
    if (!nullable) add(fieldPath, "required", "Required UUIDv7 field is missing.");
    return;
  }
  if (value === null) {
    if (!nullable) add(fieldPath, "invalid_format", "Must be a UUIDv7 string.");
    return;
  }
  if (!isUuidV7(value)) {
    add(fieldPath, "invalid_format", "Must be a canonical lowercase UUIDv7 string.");
  }
}

function validateCoordinate(value: unknown, path: string, add: AddIssue): value is number {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    add(path, "invalid_coordinate", "Coordinate must be a finite number.");
    return false;
  }
  if (value < 0 || value > 1) {
    add(path, "invalid_coordinate", "Coordinate must be within [0, 1].");
    return false;
  }
  return true;
}

function validatePoint(value: unknown, path: string, add: AddIssue): boolean {
  if (!isRecord(value)) {
    add(path, "invalid_format", "Point must be an object with x and y.");
    return false;
  }
  rejectUnknown(value, ["x", "y"], path, add);
  let ok = true;
  if (value.x === undefined) {
    add(join(path, "x"), "required", "Coordinate x is required.");
    ok = false;
  } else if (!validateCoordinate(value.x, join(path, "x"), add)) {
    ok = false;
  }
  if (value.y === undefined) {
    add(join(path, "y"), "required", "Coordinate y is required.");
    ok = false;
  } else if (!validateCoordinate(value.y, join(path, "y"), add)) {
    ok = false;
  }
  return ok;
}

function validateStyle(value: unknown, path: string, add: AddIssue): void {
  if (!isRecord(value)) {
    add(path, "invalid_format", "Style must be an object with color, stroke_width and opacity.");
    return;
  }
  rejectUnknown(value, ["color", "stroke_width", "opacity"], path, add);
  const colorPath = join(path, "color");
  if (value.color === undefined) {
    add(colorPath, "required", "Style color is required.");
  } else if (typeof value.color !== "string" || !HEX_COLOR_PATTERN.test(value.color)) {
    add(colorPath, "invalid_format", "Style color must be a #RRGGBB hex string.");
  }
  const strokePath = join(path, "stroke_width");
  if (value.stroke_width === undefined) {
    add(strokePath, "required", "Style stroke_width is required.");
  } else if (typeof value.stroke_width !== "number" || !Number.isFinite(value.stroke_width)) {
    add(strokePath, "invalid_format", "Style stroke_width must be a finite number.");
  } else if (value.stroke_width <= 0 || value.stroke_width > MAX_STROKE_WIDTH) {
    add(strokePath, "out_of_range", "Style stroke_width must be greater than 0 and at most 1.");
  }
  const opacityPath = join(path, "opacity");
  if (value.opacity === undefined) {
    add(opacityPath, "required", "Style opacity is required.");
  } else if (typeof value.opacity !== "number" || !Number.isFinite(value.opacity)) {
    add(opacityPath, "invalid_format", "Style opacity must be a finite number.");
  } else if (value.opacity < 0 || value.opacity > 1) {
    add(opacityPath, "out_of_range", "Style opacity must be within [0, 1].");
  }
}

function validateNonNegativeInteger(
  value: unknown,
  path: string,
  label: string,
  add: AddIssue,
): value is number {
  if (typeof value !== "number" || !Number.isInteger(value)) {
    add(path, "invalid_format", `${label} must be an integer.`);
    return false;
  }
  if (value < 0) {
    add(path, "out_of_range", `${label} must not be negative.`);
    return false;
  }
  return true;
}

function validateVideoTime(
  value: unknown,
  path: string,
  durationMs: number | null | undefined,
  add: AddIssue,
): void {
  if (!isRecord(value)) {
    add(path, "invalid_format", "Video time must be a marker {at_ms} or range {start_ms, end_ms}.");
    return;
  }
  rejectUnknown(value, ["at_ms", "start_ms", "end_ms"], path, add);
  const keys = Object.keys(value);
  const isMarker = "at_ms" in value;
  const isRange = "start_ms" in value || "end_ms" in value;
  if (isMarker && isRange) {
    add(path, "invalid_format", "Video time cannot mix marker and range fields.");
    return;
  }
  const hasDuration =
    typeof durationMs === "number" && Number.isInteger(durationMs) && durationMs >= 0;
  if (isMarker) {
    const atPath = join(path, "at_ms");
    if (value.at_ms === undefined) {
      add(atPath, "required", "Marker time at_ms is required.");
      return;
    }
    if (validateNonNegativeInteger(value.at_ms, atPath, "Marker time at_ms", add)) {
      if (hasDuration && value.at_ms > durationMs) {
        add(atPath, "out_of_range", "Marker time at_ms must not exceed media duration.");
      }
    }
    return;
  }
  if (isRange || keys.length === 0) {
    const startPath = join(path, "start_ms");
    const endPath = join(path, "end_ms");
    let startOk = false;
    let endOk = false;
    if (value.start_ms === undefined) {
      add(startPath, "required", "Range time start_ms is required.");
    } else {
      startOk = validateNonNegativeInteger(value.start_ms, startPath, "Range time start_ms", add);
    }
    if (value.end_ms === undefined) {
      add(endPath, "required", "Range time end_ms is required.");
    } else {
      endOk = validateNonNegativeInteger(value.end_ms, endPath, "Range time end_ms", add);
    }
    if (startOk && endOk) {
      const start = value.start_ms as number;
      const end = value.end_ms as number;
      if (start >= end) {
        add(startPath, "out_of_range", "Range time must satisfy start_ms < end_ms.");
      }
      if (hasDuration && end > durationMs) {
        add(endPath, "out_of_range", "Range time end_ms must not exceed media duration.");
      }
    }
    return;
  }
}

function validateActorRef(value: unknown, path: string, add: AddIssue): void {
  if (!isRecord(value)) {
    add(path, "invalid_format", "Actor must be an object with kind and id.");
    return;
  }
  rejectUnknown(value, ["kind", "id"], path, add);
  const kindPath = join(path, "kind");
  if (value.kind === undefined) {
    add(kindPath, "required", "Actor kind is required.");
  } else if (
    typeof value.kind !== "string" ||
    !(ACTOR_KINDS as readonly string[]).includes(value.kind)
  ) {
    add(kindPath, "invalid_enum", `Actor kind must be one of: ${ACTOR_KINDS.join(", ")}.`);
  }
  const idPath = join(path, "id");
  if (value.id === undefined) {
    add(idPath, "required", "Actor id is required.");
  } else if (isUuidV7(value.id)) {
    // canonical entity id
  } else if (
    typeof value.id === "string" &&
    value.id.length > 0 &&
    value.id.length <= MAX_AUTHOR_ID_LENGTH
  ) {
    // Forward-compatible external actor identifier (e.g. imported Redline rows).
  } else {
    add(idPath, "invalid_format", "Actor id must be a UUIDv7 or bounded non-empty string.");
  }
}

function validateNote(value: unknown, path: string, add: AddIssue): void {
  if (typeof value !== "string") {
    add(path, "invalid_format", "Note must be a plain-text string.");
  } else if (value.length > MAX_NOTE_LENGTH) {
    add(path, "too_long", `Note must be at most ${MAX_NOTE_LENGTH} characters.`);
  }
}

interface AnnotationContext {
  kind?: CaptureKind;
  durationMs?: number | null;
}

function validateAnnotationInto(
  value: unknown,
  path: string,
  ctx: AnnotationContext,
  add: AddIssue,
): { pinNumber?: number } {
  if (!isRecord(value)) {
    add(path, "invalid_format", "Annotation must be an object.");
    return {};
  }
  const typeValue = value.type;
  const typePath = join(path, "type");
  let type: (typeof SHAPE_TYPES)[number] | null = null;
  if (typeValue === undefined) {
    add(typePath, "required", "Annotation type is required.");
  } else if (
    typeof typeValue !== "string" ||
    !(SHAPE_TYPES as readonly string[]).includes(typeValue)
  ) {
    add(typePath, "invalid_enum", `Annotation type must be one of: ${SHAPE_TYPES.join(", ")}.`);
  } else {
    type = typeValue as (typeof SHAPE_TYPES)[number];
  }

  const common = ["id", "type", "style", "time", "note", "author", "created_at"];
  let shapeFields: readonly string[] = [];
  if (type === "rectangle" || type === "ellipse") shapeFields = ["x", "y", "width", "height"];
  else if (type === "arrow") shapeFields = ["from", "to"];
  else if (type === "freehand") shapeFields = ["points", "closed"];
  else if (type === "pin") shapeFields = ["x", "y", "number"];
  if (type) rejectUnknown(value, [...common, ...shapeFields], path, add);
  else {
    // Without a known type, still reject fields that are never valid on any shape.
    const allKnown = [
      ...common,
      "x",
      "y",
      "width",
      "height",
      "from",
      "to",
      "points",
      "closed",
      "number",
    ];
    rejectUnknown(value, allKnown, path, add);
  }

  const idPath = join(path, "id");
  if (value.id === undefined) {
    add(idPath, "required", "Annotation id is required.");
  } else if (!isUuidV7(value.id)) {
    add(idPath, "invalid_format", "Annotation id must be a canonical lowercase UUIDv7.");
  }

  const stylePath = join(path, "style");
  if (value.style === undefined) add(stylePath, "required", "Annotation style is required.");
  else validateStyle(value.style, stylePath, add);

  const timePath = join(path, "time");
  if (value.time === undefined) {
    if (ctx.kind === "video") {
      add(timePath, "required", "Video annotations require a time marker or range.");
    }
  } else {
    validateVideoTime(value.time, timePath, ctx.durationMs, add);
  }

  if (value.note !== undefined) validateNote(value.note, join(path, "note"), add);
  if (value.author !== undefined) validateActorRef(value.author, join(path, "author"), add);
  if (value.created_at !== undefined) {
    validateRfc3339(value.created_at, join(path, "created_at"), add);
  }

  let pinNumber: number | undefined;
  if (type === "rectangle" || type === "ellipse") {
    const xPath = join(path, "x");
    const yPath = join(path, "y");
    const wPath = join(path, "width");
    const hPath = join(path, "height");
    let x: number | null = null;
    let y: number | null = null;
    if (value.x === undefined) add(xPath, "required", "x is required.");
    else if (validateCoordinate(value.x, xPath, add)) x = value.x;
    if (value.y === undefined) add(yPath, "required", "y is required.");
    else if (validateCoordinate(value.y, yPath, add)) y = value.y;
    if (value.width === undefined) add(wPath, "required", "width is required.");
    else if (typeof value.width !== "number" || !Number.isFinite(value.width)) {
      add(wPath, "invalid_coordinate", "width must be a finite number.");
    } else if (value.width <= 0) {
      add(wPath, "invalid_coordinate", "width must be greater than 0.");
    } else if (value.width > 1) {
      add(wPath, "invalid_coordinate", "width must be within (0, 1].");
    } else if (x !== null && x + value.width > 1 + COORDINATE_EPSILON) {
      add(wPath, "invalid_coordinate", "x + width must not exceed 1.");
    }
    if (value.height === undefined) add(hPath, "required", "height is required.");
    else if (typeof value.height !== "number" || !Number.isFinite(value.height)) {
      add(hPath, "invalid_coordinate", "height must be a finite number.");
    } else if (value.height <= 0) {
      add(hPath, "invalid_coordinate", "height must be greater than 0.");
    } else if (value.height > 1) {
      add(hPath, "invalid_coordinate", "height must be within (0, 1].");
    } else if (y !== null && y + value.height > 1 + COORDINATE_EPSILON) {
      add(hPath, "invalid_coordinate", "y + height must not exceed 1.");
    }
  } else if (type === "arrow") {
    const fromPath = join(path, "from");
    const toPath = join(path, "to");
    if (value.from === undefined) add(fromPath, "required", "Arrow from point is required.");
    else validatePoint(value.from, fromPath, add);
    if (value.to === undefined) add(toPath, "required", "Arrow to point is required.");
    else validatePoint(value.to, toPath, add);
  } else if (type === "freehand") {
    const pointsPath = join(path, "points");
    const closedPath = join(path, "closed");
    if (value.points === undefined) {
      add(pointsPath, "required", "Freehand points are required.");
    } else if (!Array.isArray(value.points)) {
      add(pointsPath, "invalid_format", "Freehand points must be an array.");
    } else {
      if (value.points.length < 2) {
        add(pointsPath, "out_of_range", "Freehand requires at least 2 points.");
      }
      if (value.points.length > MAX_FREEHAND_POINTS) {
        add(
          pointsPath,
          "out_of_range",
          `Freehand must have at most ${MAX_FREEHAND_POINTS} points.`,
        );
      }
      const limit = Math.min(value.points.length, MAX_FREEHAND_POINTS);
      for (let i = 0; i < limit; i += 1) {
        validatePoint(value.points[i], join(pointsPath, i), add);
      }
    }
    if (value.closed === undefined) {
      add(closedPath, "required", "Freehand closed flag is required.");
    } else if (typeof value.closed !== "boolean") {
      add(closedPath, "invalid_format", "Freehand closed must be a boolean.");
    }
  } else if (type === "pin") {
    const xPath = join(path, "x");
    const yPath = join(path, "y");
    const numberPath = join(path, "number");
    if (value.x === undefined) add(xPath, "required", "x is required.");
    else validateCoordinate(value.x, xPath, add);
    if (value.y === undefined) add(yPath, "required", "y is required.");
    else validateCoordinate(value.y, yPath, add);
    if (value.number === undefined) {
      add(numberPath, "required", "Pin number is required.");
    } else if (typeof value.number !== "number" || !Number.isInteger(value.number)) {
      add(numberPath, "invalid_format", "Pin number must be an integer.");
    } else if (value.number < 1) {
      add(numberPath, "out_of_range", "Pin number must be at least 1.");
    } else {
      pinNumber = value.number;
    }
  }
  return pinNumber === undefined ? {} : { pinNumber };
}

function validateAnnotationsArray(
  value: unknown,
  path: string,
  ctx: AnnotationContext,
  add: AddIssue,
): void {
  if (value === undefined) {
    add(path, "required", "Annotations array is required.");
    return;
  }
  if (!Array.isArray(value)) {
    add(path, "invalid_format", "Annotations must be an array.");
    return;
  }
  if (value.length > MAX_ANNOTATIONS_PER_CAPTURE) {
    add(path, "out_of_range", `At most ${MAX_ANNOTATIONS_PER_CAPTURE} annotations are allowed.`);
  }
  const limit = Math.min(value.length, MAX_ANNOTATIONS_PER_CAPTURE);
  const pins = new Set<number>();
  for (let i = 0; i < limit; i += 1) {
    const itemPath = join(path, i);
    const { pinNumber } = validateAnnotationInto(value[i], itemPath, ctx, add);
    if (pinNumber !== undefined) {
      if (pins.has(pinNumber)) {
        add(
          join(itemPath, "number"),
          "invalid_format",
          "Pin numbers must be unique within a capture.",
        );
      } else {
        pins.add(pinNumber);
      }
    }
  }
}

function validateViewport(value: unknown, path: string, add: AddIssue): void {
  if (!isRecord(value)) {
    add(path, "invalid_format", "Viewport must be an object.");
    return;
  }
  rejectUnknown(
    value,
    ["width", "height", "device_scale_factor", "scroll_x", "scroll_y"],
    path,
    add,
  );
  for (const key of ["width", "height"] as const) {
    const p = join(path, key);
    if (value[key] === undefined) add(p, "required", `Viewport ${key} is required.`);
    else if (
      typeof value[key] !== "number" ||
      !Number.isInteger(value[key]) ||
      (value[key] as number) <= 0
    ) {
      add(p, "out_of_range", `Viewport ${key} must be a positive integer.`);
    }
  }
  const dsfPath = join(path, "device_scale_factor");
  if (value.device_scale_factor === undefined) {
    add(dsfPath, "required", "Viewport device_scale_factor is required.");
  } else if (
    typeof value.device_scale_factor !== "number" ||
    !Number.isFinite(value.device_scale_factor) ||
    value.device_scale_factor <= 0
  ) {
    add(dsfPath, "out_of_range", "Viewport device_scale_factor must be a positive finite number.");
  }
  for (const key of ["scroll_x", "scroll_y"] as const) {
    const p = join(path, key);
    if (value[key] === undefined) add(p, "required", `Viewport ${key} is required.`);
    else if (typeof value[key] !== "number" || !Number.isFinite(value[key])) {
      add(p, "invalid_format", `Viewport ${key} must be a finite number.`);
    }
  }
}

interface MediaContext {
  durationMs: number | null;
  valid: boolean;
}

function validateMedia(value: unknown, path: string, add: AddIssue): MediaContext {
  if (!isRecord(value)) {
    add(path, "invalid_format", "Media metadata must be an object.");
    return { durationMs: null, valid: false };
  }
  rejectUnknown(
    value,
    [
      "artifact_id",
      "sha256",
      "mime",
      "size_bytes",
      "width",
      "height",
      "duration_ms",
      "fps",
      "frame_count",
    ],
    path,
    add,
  );
  let valid = true;
  const fail = () => {
    valid = false;
  };
  if (value.artifact_id === undefined) {
    add(join(path, "artifact_id"), "required", "Media artifact_id is required.");
    fail();
  } else if (!isUuidV7(value.artifact_id)) {
    add(join(path, "artifact_id"), "invalid_format", "Media artifact_id must be a UUIDv7.");
    fail();
  }
  if (value.sha256 === undefined) {
    add(join(path, "sha256"), "required", "Media sha256 is required.");
    fail();
  } else if (typeof value.sha256 !== "string" || !SHA256_PATTERN.test(value.sha256)) {
    add(join(path, "sha256"), "invalid_format", "Media sha256 must be 'sha256:<64 lowercase hex>'.");
    fail();
  }
  if (value.mime === undefined) {
    add(join(path, "mime"), "required", "Media mime is required.");
    fail();
  } else if (typeof value.mime !== "string" || !MIME_TYPE_PATTERN.test(value.mime)) {
    add(join(path, "mime"), "invalid_format", "Media mime must be a lowercase IANA MIME type.");
    fail();
  }
  const sizePath = join(path, "size_bytes");
  if (value.size_bytes === undefined) {
    add(sizePath, "required", "Media size_bytes is required.");
    fail();
  } else if (
    typeof value.size_bytes !== "number" ||
    !Number.isInteger(value.size_bytes) ||
    value.size_bytes <= 0
  ) {
    add(sizePath, "out_of_range", "Media size_bytes must be a positive integer.");
    fail();
  }
  for (const key of ["width", "height"] as const) {
    const p = join(path, key);
    if (value[key] === undefined) {
      add(p, "required", `Media ${key} is required.`);
      fail();
    } else if (
      typeof value[key] !== "number" ||
      !Number.isInteger(value[key]) ||
      (value[key] as number) <= 0
    ) {
      add(p, "out_of_range", `Media ${key} must be a positive integer.`);
      fail();
    }
  }

  let durationMs: number | null = null;
  const durationPath = join(path, "duration_ms");
  if (value.duration_ms === undefined) {
    add(durationPath, "required", "Media duration_ms is required (null for non-video captures).");
    fail();
  } else if (value.duration_ms !== null) {
    if (
      typeof value.duration_ms !== "number" ||
      !Number.isInteger(value.duration_ms) ||
      value.duration_ms <= 0
    ) {
      add(durationPath, "out_of_range", "Media duration_ms must be a positive integer or null.");
      fail();
    } else {
      durationMs = value.duration_ms;
    }
  }

  const fpsPath = join(path, "fps");
  if (value.fps === undefined) {
    add(fpsPath, "required", "Media fps is required (null when not applicable).");
    fail();
  } else if (value.fps !== null) {
    if (typeof value.fps !== "number" || !Number.isFinite(value.fps) || value.fps <= 0) {
      add(fpsPath, "out_of_range", "Media fps must be a positive finite number or null.");
      fail();
    }
  }

  const frameCountPath = join(path, "frame_count");
  if (value.frame_count === undefined) {
    add(frameCountPath, "required", "Media frame_count is required (null when not applicable).");
    fail();
  } else if (value.frame_count !== null) {
    if (
      typeof value.frame_count !== "number" ||
      !Number.isInteger(value.frame_count) ||
      value.frame_count <= 0
    ) {
      add(frameCountPath, "out_of_range", "Media frame_count must be a positive integer or null.");
      fail();
    }
  }
  return { durationMs, valid };
}

const CAPTURE_FIELDS = [
  "schema_version",
  "id",
  "project_id",
  "task_id",
  "run_id",
  "round_id",
  "kind",
  "source",
  "created_at",
  "created_by",
  "url",
  "page_title",
  "viewport",
  "media",
  "annotations",
  "trace_artifact_id",
  "summary",
] as const;

function validateText(
  value: unknown,
  path: string,
  label: string,
  maxLength: number,
  add: AddIssue,
): void {
  if (typeof value !== "string") {
    add(path, "invalid_format", `${label} must be a string.`);
  } else if (value.length > maxLength) {
    add(path, "too_long", `${label} must be at most ${maxLength} characters.`);
  }
}

/** Validate one annotation against schema v1 rules. */
export function validateAnnotation(
  input: unknown,
  options: AnnotationValidationOptions = {},
): ValidationResult<Annotation> {
  const issues: ValidationIssue[] = [];
  const add: AddIssue = (path, code, message) => {
    issues.push({ location: "body", path, code, message });
  };
  validateAnnotationInto(
    input,
    options.path ?? "",
    { kind: options.kind, durationMs: options.duration_ms ?? null },
    add,
  );
  return finalize<Annotation>(input, issues);
}

/** Validate a wire VisualCapture (schema v1). */
export function validateCapture(input: unknown): ValidationResult<VisualCapture> {
  const issues: ValidationIssue[] = [];
  const add: AddIssue = (path, code, message) => {
    issues.push({ location: "body", path, code, message });
  };
  if (!isRecord(input)) {
    add("", "invalid_format", "Capture must be an object.");
    return finalize<VisualCapture>(input, issues);
  }
  rejectUnknown(input, CAPTURE_FIELDS, "", add);

  if (input.schema_version === undefined) {
    add("/schema_version", "required", "schema_version is required.");
  } else if (input.schema_version !== CAPTURE_SCHEMA_VERSION) {
    add("/schema_version", "invalid_enum", "schema_version must be 1.");
  }

  validateUuidField(input, "id", "", false, add);
  validateUuidField(input, "project_id", "", false, add);
  validateUuidField(input, "task_id", "", true, add);
  validateUuidField(input, "run_id", "", true, add);
  validateUuidField(input, "round_id", "", false, add);

  let kind: CaptureKind | undefined;
  if (input.kind === undefined) {
    add("/kind", "required", "Capture kind is required.");
  } else if (
    typeof input.kind !== "string" ||
    !(CAPTURE_KINDS as readonly string[]).includes(input.kind)
  ) {
    add("/kind", "invalid_enum", `Capture kind must be one of: ${CAPTURE_KINDS.join(", ")}.`);
  } else {
    kind = input.kind as CaptureKind;
  }

  if (input.source === undefined) {
    add("/source", "required", "Capture source is required.");
  } else if (
    typeof input.source !== "string" ||
    !(CAPTURE_SOURCES as readonly string[]).includes(input.source)
  ) {
    add("/source", "invalid_enum", `Capture source must be one of: ${CAPTURE_SOURCES.join(", ")}.`);
  }

  if (input.created_at === undefined) add("/created_at", "required", "created_at is required.");
  else validateRfc3339(input.created_at, "/created_at", add);

  if (input.created_by === undefined) add("/created_by", "required", "created_by is required.");
  else validateActorRef(input.created_by, "/created_by", add);

  if (input.url === undefined) add("/url", "required", "url is required.");
  else validateText(input.url, "/url", "url", MAX_URL_LENGTH, add);
  if (input.page_title === undefined) add("/page_title", "required", "page_title is required.");
  else validateText(input.page_title, "/page_title", "page_title", MAX_PAGE_TITLE_LENGTH, add);

  if (input.viewport === undefined) add("/viewport", "required", "viewport is required.");
  else validateViewport(input.viewport, "/viewport", add);

  let media: MediaContext = { durationMs: null, valid: false };
  if (input.media === undefined) add("/media", "required", "media is required.");
  else media = validateMedia(input.media, "/media", add);

  if (kind === "video" && isRecord(input.media) && input.media.duration_ms === null) {
    add("/media/duration_ms", "required", "Video captures require a positive duration_ms.");
  }

  const annotationCtx: AnnotationContext = { kind, durationMs: media.durationMs };
  validateAnnotationsArray(input.annotations, "/annotations", annotationCtx, add);

  validateUuidField(input, "trace_artifact_id", "", true, add);
  if (input.trace_artifact_id === undefined) {
    add("/trace_artifact_id", "required", "trace_artifact_id is required (null when unused).");
  }
  if (kind === "trace") {
    const mediaMime = isRecord(input.media) ? input.media.mime : undefined;
    if (input.trace_artifact_id === null && mediaMime !== "application/json") {
      add(
        "/trace_artifact_id",
        "required",
        "Trace captures require trace_artifact_id or an application/json media artifact.",
      );
    }
  }

  if (input.summary !== undefined) {
    validateText(input.summary, "/summary", "summary", MAX_SUMMARY_LENGTH, add);
  }
  return finalize<VisualCapture>(input, issues);
}

/** Validate a VisualRound (docs/CONTRACTS.md §8.3). */
export function validateRound(input: unknown): ValidationResult<VisualRound> {
  const issues: ValidationIssue[] = [];
  const add: AddIssue = (path, code, message) => {
    issues.push({ location: "body", path, code, message });
  };
  if (!isRecord(input)) {
    add("", "invalid_format", "Round must be an object.");
    return finalize<VisualRound>(input, issues);
  }
  rejectUnknown(
    input,
    [
      "schema_version",
      "id",
      "project_id",
      "task_id",
      "run_id",
      "capture_id",
      "kind",
      "round_number",
      "previous_round_id",
      "created_at",
      "created_by",
      "summary",
      "artifacts",
    ],
    "",
    add,
  );
  if (input.schema_version === undefined) {
    add("/schema_version", "required", "schema_version is required.");
  } else if (input.schema_version !== ROUND_SCHEMA_VERSION) {
    add("/schema_version", "invalid_enum", "schema_version must be 1.");
  }
  validateUuidField(input, "id", "", false, add);
  validateUuidField(input, "project_id", "", false, add);
  validateUuidField(input, "task_id", "", true, add);
  validateUuidField(input, "run_id", "", true, add);
  validateUuidField(input, "capture_id", "", false, add);
  validateUuidField(input, "previous_round_id", "", true, add);
  if (input.previous_round_id === undefined) {
    add("/previous_round_id", "required", "previous_round_id is required (null for round 1).");
  }
  if (input.kind === undefined) {
    add("/kind", "required", "Round kind is required.");
  } else if (
    typeof input.kind !== "string" ||
    !(ROUND_KINDS as readonly string[]).includes(input.kind)
  ) {
    add("/kind", "invalid_enum", `Round kind must be one of: ${ROUND_KINDS.join(", ")}.`);
  }
  if (input.round_number === undefined) {
    add("/round_number", "required", "round_number is required.");
  } else if (
    typeof input.round_number !== "number" ||
    !Number.isInteger(input.round_number) ||
    input.round_number < 1
  ) {
    add("/round_number", "out_of_range", "round_number must be an integer >= 1.");
  }
  if (input.created_at === undefined) add("/created_at", "required", "created_at is required.");
  else validateRfc3339(input.created_at, "/created_at", add);
  if (input.created_by === undefined) add("/created_by", "required", "created_by is required.");
  else validateActorRef(input.created_by, "/created_by", add);
  if (input.summary !== undefined) {
    validateText(input.summary, "/summary", "summary", MAX_SUMMARY_LENGTH, add);
  }
  if (input.artifacts === undefined) {
    add("/artifacts", "required", "artifacts array is required.");
  } else if (!Array.isArray(input.artifacts)) {
    add("/artifacts", "invalid_format", "artifacts must be an array.");
  } else {
    if (input.artifacts.length > MAX_ROUND_ARTIFACTS) {
      add("/artifacts", "out_of_range", `At most ${MAX_ROUND_ARTIFACTS} artifacts are allowed.`);
    }
    const limit = Math.min(input.artifacts.length, MAX_ROUND_ARTIFACTS);
    for (let i = 0; i < limit; i += 1) {
      const itemPath = join("/artifacts", i);
      const item = input.artifacts[i];
      if (!isRecord(item)) {
        add(itemPath, "invalid_format", "Artifact reference must be an object.");
        continue;
      }
      rejectUnknown(item, ["kind", "artifact_id", "sha256"], itemPath, add);
      if (item.kind === undefined) {
        add(join(itemPath, "kind"), "required", "Artifact kind is required.");
      } else if (
        typeof item.kind !== "string" ||
        !(ARTIFACT_KINDS as readonly string[]).includes(item.kind)
      ) {
        add(
          join(itemPath, "kind"),
          "invalid_enum",
          `Artifact kind must be one of: ${ARTIFACT_KINDS.join(", ")}.`,
        );
      }
      if (!isUuidV7(item.artifact_id)) {
        add(
          join(itemPath, "artifact_id"),
          item.artifact_id === undefined ? "required" : "invalid_format",
          "Artifact id must be a UUIDv7.",
        );
      }
      if (item.sha256 === undefined) {
        add(join(itemPath, "sha256"), "required", "Artifact sha256 is required.");
      } else if (typeof item.sha256 !== "string" || !SHA256_PATTERN.test(item.sha256)) {
        add(
          join(itemPath, "sha256"),
          "invalid_format",
          "Artifact sha256 must be 'sha256:<64 lowercase hex>'.",
        );
      }
    }
  }
  return finalize<VisualRound>(input, issues);
}

const DRAFT_FIELDS = [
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
  "image_data_url",
  "upload_state",
  "last_error",
] as const;

const PNG_DATA_URL_PATTERN = /^data:image\/png;base64,[A-Za-z0-9+/]+={0,2}$/;

/** Validate a client-local CaptureDraft (offline draft shape). */
export function validateDraft(input: unknown): ValidationResult<CaptureDraft> {
  const issues: ValidationIssue[] = [];
  const add: AddIssue = (path, code, message) => {
    issues.push({ location: "body", path, code, message });
  };
  if (!isRecord(input)) {
    add("", "invalid_format", "Draft must be an object.");
    return finalize<CaptureDraft>(input, issues);
  }
  rejectUnknown(input, DRAFT_FIELDS, "", add);
  if (input.schema_version === undefined) {
    add("/schema_version", "required", "schema_version is required.");
  } else if (input.schema_version !== DRAFT_SCHEMA_VERSION) {
    add("/schema_version", "invalid_enum", "Draft schema_version must be 1.");
  }
  if (input.draft_id === undefined) {
    add("/draft_id", "required", "draft_id is required.");
  } else if (!isUuidV7(input.draft_id)) {
    add("/draft_id", "invalid_format", "draft_id must be a canonical lowercase UUIDv7.");
  }
  if (input.created_at === undefined) add("/created_at", "required", "created_at is required.");
  else validateRfc3339(input.created_at, "/created_at", add);
  if (input.updated_at === undefined) add("/updated_at", "required", "updated_at is required.");
  else validateRfc3339(input.updated_at, "/updated_at", add);
  if (input.kind === undefined) {
    add("/kind", "required", "Draft kind is required.");
  } else if (input.kind !== "screenshot") {
    add("/kind", "invalid_enum", "Draft v1 kind must be 'screenshot'.");
  }
  if (input.source === undefined) {
    add("/source", "required", "Draft source is required.");
  } else if (input.source !== "extension") {
    add("/source", "invalid_enum", "Draft v1 source must be 'extension'.");
  }
  validateUuidField(input, "project_id", "", true, add);
  validateUuidField(input, "task_id", "", true, add);
  if (input.project_id === undefined) {
    add("/project_id", "required", "project_id is required (null before upload).");
  }
  if (input.task_id === undefined) {
    add("/task_id", "required", "task_id is required (null before upload).");
  }
  if (input.url === undefined) add("/url", "required", "url is required.");
  else validateText(input.url, "/url", "url", MAX_URL_LENGTH, add);
  if (input.page_title === undefined) add("/page_title", "required", "page_title is required.");
  else validateText(input.page_title, "/page_title", "page_title", MAX_PAGE_TITLE_LENGTH, add);
  if (input.viewport === undefined) add("/viewport", "required", "viewport is required.");
  else validateViewport(input.viewport, "/viewport", add);

  if (input.media === undefined) {
    add("/media", "required", "Draft media metadata is required.");
  } else if (!isRecord(input.media)) {
    add("/media", "invalid_format", "Draft media must be an object.");
  } else {
    const media = input.media;
    rejectUnknown(media, ["mime", "size_bytes", "width", "height"], "/media", add);
    if (media.mime !== "image/png") {
      add("/media/mime", "invalid_enum", "Draft media mime must be 'image/png'.");
    }
    if (
      typeof media.size_bytes !== "number" ||
      !Number.isInteger(media.size_bytes) ||
      media.size_bytes <= 0
    ) {
      add("/media/size_bytes", "out_of_range", "Draft media size_bytes must be a positive integer.");
    }
    for (const key of ["width", "height"] as const) {
      const p = join("/media", key);
      if (
        typeof media[key] !== "number" ||
        !Number.isInteger(media[key]) ||
        (media[key] as number) <= 0
      ) {
        add(p, "out_of_range", `Draft media ${key} must be a positive integer.`);
      }
    }
  }

  validateAnnotationsArray(input.annotations, "/annotations", { kind: "screenshot", durationMs: null }, add);

  if (input.summary === undefined) {
    add("/summary", "required", "summary is required (use an empty string when blank).");
  } else {
    validateText(input.summary, "/summary", "summary", MAX_SUMMARY_LENGTH, add);
  }

  if (input.image_data_url === undefined) {
    add("/image_data_url", "required", "image_data_url is required.");
  } else if (
    typeof input.image_data_url !== "string" ||
    !PNG_DATA_URL_PATTERN.test(input.image_data_url)
  ) {
    add("/image_data_url", "invalid_format", "image_data_url must be a PNG data URL.");
  }

  if (input.upload_state === undefined) {
    add("/upload_state", "required", "upload_state is required.");
  } else if (
    typeof input.upload_state !== "string" ||
    !(DRAFT_UPLOAD_STATES as readonly string[]).includes(input.upload_state)
  ) {
    add(
      "/upload_state",
      "invalid_enum",
      `upload_state must be one of: ${DRAFT_UPLOAD_STATES.join(", ")}.`,
    );
  }
  if (input.last_error !== undefined) {
    validateText(input.last_error, "/last_error", "last_error", MAX_LAST_ERROR_LENGTH, add);
  }
  return finalize<CaptureDraft>(input, issues);
}

export class CaptureValidationError extends Error {
  readonly issues: ValidationIssue[];

  constructor(issues: ValidationIssue[], message?: string) {
    const first = issues[0];
    super(
      message ??
        (first
          ? `Invalid capture data at ${first.path || "/"}: ${first.message}`
          : "Invalid capture data."),
    );
    this.name = "CaptureValidationError";
    this.issues = issues;
  }
}

export class UnsupportedSchemaVersionError extends Error {
  readonly found: unknown;
  readonly supported: readonly number[];

  constructor(found: unknown, supported: readonly number[] = [CAPTURE_SCHEMA_VERSION]) {
    super(`Unsupported schema_version ${String(found)}; supported: ${supported.join(", ")}.`);
    this.name = "UnsupportedSchemaVersionError";
    this.found = found;
    this.supported = supported;
  }
}

function assertOk<T>(result: ValidationResult<T>): T {
  if (!result.ok) throw new CaptureValidationError(result.issues);
  return result.value;
}

export function assertValidAnnotation(
  input: unknown,
  options: AnnotationValidationOptions = {},
): Annotation {
  return assertOk(validateAnnotation(input, options));
}

export function assertValidCapture(input: unknown): VisualCapture {
  return assertOk(validateCapture(input));
}

export function assertValidRound(input: unknown): VisualRound {
  return assertOk(validateRound(input));
}

export function assertValidDraft(input: unknown): CaptureDraft {
  return assertOk(validateDraft(input));
}

/** Validate a capture after migrating/version-checking it. Only schema v1 exists today. */
export function migrateCapture(raw: unknown): VisualCapture {
  if (!isRecord(raw)) {
    throw new CaptureValidationError([
      { location: "body", path: "", code: "invalid_format", message: "Capture must be an object." },
    ]);
  }
  if (raw.schema_version === undefined) {
    throw new CaptureValidationError([
      {
        location: "body",
        path: "/schema_version",
        code: "required",
        message: "schema_version is required.",
      },
    ]);
  }
  if (raw.schema_version !== CAPTURE_SCHEMA_VERSION) {
    throw new UnsupportedSchemaVersionError(raw.schema_version);
  }
  return assertValidCapture(raw);
}

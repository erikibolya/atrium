/**
 * Pure annotation editor state and drawing math built on @atrium/annotations schema v1.
 *
 * Coordinates are normalized [0,1] against natural media dimensions. Pointer drags clamp to
 * bounds; shapes are validated with the shared validator before entering state. Undo/redo is
 * client-side only; pins are numbered max(existing)+1 and stay stable across delete/undo.
 */
import {
  MAX_FREEHAND_POINTS,
  MAX_NOTE_LENGTH,
  clampAnnotation,
  clampPoint,
  dragRect,
  newUuidV7,
  nextPinNumber,
  translateAnnotation,
  validateAnnotation,
  type Annotation,
  type AnnotationStyle,
  type Point,
} from "@atrium/annotations";
import { DEFAULT_THEME_ID, getBuiltInTheme } from "@atrium/tokens";
import { CaptureDraftValidationError } from "./draft";
import type {
  CaptureAnnotationDraftInput,
  CaptureTool,
  DesktopDraftKind,
  NormalizedRegion,
} from "./types";

export const DEFAULT_STROKE_WIDTH = 0.003;
export const DEFAULT_OPACITY = 1;
export const MAX_UNDO_DEPTH = 50;
export const MAX_DRAG_HISTORY = 200;
export const MIN_ZOOM = 0.5;
export const MAX_ZOOM = 4;
export const ZOOM_STEP = 0.25;

export interface CaptureAnnotationColor {
  key: "red" | "yellow" | "green" | "blue";
  token: string;
  className: string;
}

/** Palette keys map to @atrium/tokens annotation tokens (no raw color literals here). */
export const CAPTURE_ANNOTATION_COLORS: readonly CaptureAnnotationColor[] = [
  { key: "red", token: "annotation-red", className: "bg-annotation-red" },
  { key: "yellow", token: "annotation-yellow", className: "bg-annotation-yellow" },
  { key: "green", token: "annotation-green", className: "bg-annotation-green" },
  { key: "blue", token: "annotation-blue", className: "bg-annotation-blue" },
];

export function annotationColorHex(key: CaptureAnnotationColor["key"]): string {
  const theme = getBuiltInTheme(DEFAULT_THEME_ID)!;
  return theme.tokens.annotations[`annotation-${key}`];
}

export function defaultAnnotationStyle(
  key: CaptureAnnotationColor["key"] = "red",
): AnnotationStyle {
  return {
    color: annotationColorHex(key),
    stroke_width: DEFAULT_STROKE_WIDTH,
    opacity: DEFAULT_OPACITY,
  };
}

export interface AnnotationEditorState {
  annotations: Annotation[];
  selectedId: string | null;
  past: Annotation[][];
  future: Annotation[][];
}

export function createEditorState(
  annotations: readonly Annotation[] = [],
  selectedId: string | null = null,
): AnnotationEditorState {
  return {
    annotations: annotations.map((annotation) => annotation),
    selectedId,
    past: [],
    future: [],
  };
}

function cloneList(annotations: readonly Annotation[]): Annotation[] {
  return annotations.map((annotation) => annotation);
}

export function canUndo(state: AnnotationEditorState): boolean {
  return state.past.length > 0;
}

export function canRedo(state: AnnotationEditorState): boolean {
  return state.future.length > 0;
}

function commit(
  state: AnnotationEditorState,
  next: readonly Annotation[],
  selectedId: string | null = state.selectedId,
): AnnotationEditorState {
  const past = [...state.past, cloneList(state.annotations)].slice(-MAX_UNDO_DEPTH);
  const nextSelected =
    selectedId !== null && next.some((annotation) => annotation.id === selectedId)
      ? selectedId
      : null;
  return {
    annotations: cloneList(next),
    selectedId: nextSelected,
    past,
    future: [],
  };
}

export function undo(state: AnnotationEditorState): AnnotationEditorState {
  const previous = state.past[state.past.length - 1];
  if (!previous) return state;
  return {
    annotations: cloneList(previous),
    selectedId:
      state.selectedId && previous.some((annotation) => annotation.id === state.selectedId)
        ? state.selectedId
        : null,
    past: state.past.slice(0, -1),
    future: [cloneList(state.annotations), ...state.future].slice(0, MAX_UNDO_DEPTH),
  };
}

export function redo(state: AnnotationEditorState): AnnotationEditorState {
  const next = state.future[0];
  if (!next) return state;
  return {
    annotations: cloneList(next),
    selectedId:
      state.selectedId && next.some((annotation) => annotation.id === state.selectedId)
        ? state.selectedId
        : null,
    past: [...state.past, cloneList(state.annotations)].slice(-MAX_UNDO_DEPTH),
    future: state.future.slice(1),
  };
}

export function selectAnnotation(
  state: AnnotationEditorState,
  annotationId: string | null,
): AnnotationEditorState {
  if (annotationId !== null && !state.annotations.some((item) => item.id === annotationId)) {
    return { ...state, selectedId: null };
  }
  return { ...state, selectedId: annotationId };
}

export function createAnnotationFromDrag(
  input: CaptureAnnotationDraftInput,
  existing: readonly Annotation[] = [],
): Annotation {
  const kind: DesktopDraftKind = input.kind ?? "screenshot";
  const style: AnnotationStyle = { ...input.style };
  const base: Record<string, unknown> = {
    id: input.id ?? newUuidV7(),
    style,
  };
  if (input.note !== undefined && input.note !== "") {
    if (input.note.length > MAX_NOTE_LENGTH) {
      throw new CaptureDraftValidationError([
        {
          path: "/note",
          code: "too_long",
          message: `Note must be at most ${MAX_NOTE_LENGTH} characters.`,
        },
      ]);
    }
    base.note = input.note;
  }
  if (input.time !== undefined) base.time = input.time;
  let candidate: Record<string, unknown>;
  switch (input.tool) {
    case "rectangle":
    case "ellipse": {
      const rect = dragRect(clampPoint(input.start), clampPoint(input.end));
      if (rect.width <= 0 || rect.height <= 0) {
        throw new CaptureDraftValidationError([
          {
            path: "/annotations",
            code: "invalid_coordinate",
            message: "Shapes need a non-zero width and height.",
          },
        ]);
      }
      candidate = { ...base, type: input.tool, ...rect };
      break;
    }
    case "arrow": {
      const from = clampPoint(input.start);
      const to = clampPoint(input.end);
      candidate = { ...base, type: "arrow", from, to };
      break;
    }
    case "freehand": {
      const rawPoints = input.points && input.points.length >= 2 ? input.points : [input.start, input.end];
      if (rawPoints.length > MAX_FREEHAND_POINTS) {
        throw new CaptureDraftValidationError([
          {
            path: "/annotations",
            code: "out_of_range",
            message: `Freehand accepts at most ${MAX_FREEHAND_POINTS} points.`,
          },
        ]);
      }
      const points = rawPoints.map(clampPoint);
      candidate = { ...base, type: "freehand", points, closed: false };
      break;
    }
    case "pin": {
      const point = clampPoint(input.start);
      candidate = {
        ...base,
        type: "pin",
        x: point.x,
        y: point.y,
        number: nextPinNumber(existing),
      };
      break;
    }
  }
  const result = validateAnnotation(candidate, {
    kind,
    duration_ms: kind === "video" ? input.durationMs ?? null : null,
  });
  if (!result.ok) {
    throw new CaptureDraftValidationError(
      result.issues.map((issue) => ({
        path: issue.path || "/annotations",
        code: issue.code,
        message: issue.message,
      })),
    );
  }
  if (kind === "screenshot" && result.value.time !== undefined) {
    throw new CaptureDraftValidationError([
      {
        path: "/time",
        code: "invalid_format",
        message: "Timecodes are only valid for video captures.",
      },
    ]);
  }
  return result.value;
}

export function addShape(
  state: AnnotationEditorState,
  input: CaptureAnnotationDraftInput,
): { state: AnnotationEditorState; annotation: Annotation } {
  const annotation = createAnnotationFromDrag(input, state.annotations);
  if (state.annotations.some((item) => item.id === annotation.id)) {
    throw new CaptureDraftValidationError([
      { path: "/id", code: "invalid_format", message: "Annotation id already exists." },
    ]);
  }
  const next = commit(state, [...state.annotations, clampAnnotation(annotation)], annotation.id);
  return { state: next, annotation };
}

export function addAnnotation(
  state: AnnotationEditorState,
  annotation: Annotation,
  select = true,
): AnnotationEditorState {
  if (state.annotations.some((item) => item.id === annotation.id)) {
    throw new CaptureDraftValidationError([
      { path: "/id", code: "invalid_format", message: "Annotation id already exists." },
    ]);
  }
  return commit(
    state,
    [...state.annotations, clampAnnotation(annotation)],
    select ? annotation.id : state.selectedId,
  );
}

export function deleteAnnotation(
  state: AnnotationEditorState,
  annotationId: string = state.selectedId ?? "",
): AnnotationEditorState {
  if (!state.annotations.some((item) => item.id === annotationId)) return state;
  const next = state.annotations.filter((item) => item.id !== annotationId);
  return commit(state, next, state.selectedId === annotationId ? null : state.selectedId);
}

export function clearAnnotations(state: AnnotationEditorState): AnnotationEditorState {
  if (state.annotations.length === 0) return state;
  return commit(state, [], null);
}

export function updateAnnotationNote(
  state: AnnotationEditorState,
  annotationId: string,
  note: string,
): AnnotationEditorState {
  const index = state.annotations.findIndex((item) => item.id === annotationId);
  if (index === -1) return state;
  if (typeof note !== "string") {
    throw new CaptureDraftValidationError([
      { path: "/note", code: "invalid_format", message: "Note must be plain text." },
    ]);
  }
  if (note.length > MAX_NOTE_LENGTH) {
    throw new CaptureDraftValidationError([
      { path: "/note", code: "too_long", message: `Note must be at most ${MAX_NOTE_LENGTH} characters.` },
    ]);
  }
  const existing = state.annotations[index]!;
  const nextAnnotations = state.annotations.map((annotation, i) => {
    if (i !== index) return annotation;
    if (note === "") {
      const { note: _removed, ...rest } = annotation;
      return rest as Annotation;
    }
    return { ...existing, note } as Annotation;
  });
  return commit(state, nextAnnotations, state.selectedId);
}

export function moveAnnotation(
  state: AnnotationEditorState,
  annotationId: string,
  dx: number,
  dy: number,
): AnnotationEditorState {
  const index = state.annotations.findIndex((item) => item.id === annotationId);
  if (index === -1) return state;
  const moved = translateAnnotation(state.annotations[index]!, dx, dy);
  const next = state.annotations.map((item, i) => (i === index ? moved : item));
  return commit(state, next, state.selectedId);
}

export function replaceAnnotations(
  state: AnnotationEditorState,
  annotations: readonly Annotation[],
): AnnotationEditorState {
  return {
    annotations: cloneList(annotations),
    selectedId:
      state.selectedId && annotations.some((item) => item.id === state.selectedId)
        ? state.selectedId
        : null,
    past: state.past,
    future: state.future,
  };
}

export function annotationDisplayName(
  annotation: Annotation,
  t: (key: import("./catalog").CaptureMessageKey, params?: Record<string, string | number>) => string,
): string {
  switch (annotation.type) {
    case "rectangle":
      return t("capture.editor.annotation.rectangle");
    case "ellipse":
      return t("capture.editor.annotation.ellipse");
    case "arrow":
      return t("capture.editor.annotation.arrow");
    case "freehand":
      return t("capture.editor.annotation.freehand");
    case "pin":
      return t("capture.editor.annotation.pin", { number: annotation.number });
  }
}

/** Normalized pointer position within an element rect (width/height fallback to 1 when unmeasured). */
export function pointerToNormalized(
  rect: { left: number; top: number; width: number; height: number },
  clientX: number,
  clientY: number,
): Point {
  if (!Number.isFinite(rect.width) || !Number.isFinite(rect.height) || rect.width <= 0 || rect.height <= 0) {
    return { x: 0, y: 0 };
  }
  return clampPoint({
    x: (clientX - rect.left) / rect.width,
    y: (clientY - rect.top) / rect.height,
  });
}

/** Drag-rectangle math for on-screen pointer selection (clamped to [0,1]). */
export function dragNormalizedRect(start: Point, end: Point): NormalizedRegion {
  return dragRect(clampPoint(start), clampPoint(end));
}

export function clampZoom(value: number): number {
  if (!Number.isFinite(value)) return 1;
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(value * 100) / 100));
}

export function zoomIn(value: number): number {
  return clampZoom(value + ZOOM_STEP);
}

export function zoomOut(value: number): number {
  return clampZoom(value - ZOOM_STEP);
}

export function toolShortcut(tool: Exclude<CaptureTool, "select"> | "select"): string {
  switch (tool) {
    case "select":
      return "v";
    case "rectangle":
      return "r";
    case "ellipse":
      return "e";
    case "arrow":
      return "a";
    case "freehand":
      return "f";
    case "pin":
      return "p";
  }
}

export function toolForKey(key: string): CaptureTool | null {
  switch (key.toLowerCase()) {
    case "v":
      return "select";
    case "r":
      return "rectangle";
    case "e":
      return "ellipse";
    case "a":
      return "arrow";
    case "f":
      return "freehand";
    case "p":
      return "pin";
    default:
      return null;
  }
}

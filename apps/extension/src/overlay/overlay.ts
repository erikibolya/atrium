/**
 * Atrium Capture overlay editor (extension-origin iframe over the frozen page).
 * Draws the captured screenshot plus normalized schema-v1 annotations on a canvas using the
 * shared @atrium/annotations render plan; notes are edited in the side panel, never burned in.
 *
 * P5 extension points: video timeline/trace tools plug into the same annotation model
 * (`Annotation.time`, timecode helpers, annotationVisibleAt) and background draft persistence.
 */
import {
  MAX_FREEHAND_POINTS,
  PIN_RADIUS_NORMALIZED,
  annotationBounds,
  buildRenderPlan,
  computeFitLayout,
  dragRect,
  hitTestAnnotations,
  normalizedRectToNatural,
  simplifyPolyline,
  translateAnnotation,
  viewportToNormalized,
  type Annotation,
  type CaptureDraft,
  type Point,
  type RenderOp,
  type ShapeType,
} from "@atrium/annotations";
import { DEFAULT_STROKE_WIDTH, createAnnotationForDraft, type DrawShapeInput } from "../lib/annotation-bridge.ts";
import { MSG, type MessageResponse, type RuntimeMessage } from "../lib/messages.ts";
import { pngDataUrlToBlob } from "../lib/png.ts";

type ToolName = "select" | ShapeType;
type ColorToken = "yellow" | "orange" | "red" | "pink" | "purple" | "blue" | "teal" | "green";
type DrawTool = Exclude<ToolName, "select" | "pin">;

const THEME_STORAGE_KEY = "atrium:theme";
const MAX_HISTORY = 50;
const SELECT_TOLERANCE = 0.012;
const MIN_RECT_SIZE = 0.002;
const MIN_ARROW_LENGTH = 0.004;
const FREEHAND_SAMPLE_DISTANCE = 0.002;
const FREEHAND_SIMPLIFY_TOLERANCE = 0.0015;

const TOOL_KEYS: Record<string, ToolName> = {
  v: "select",
  r: "rectangle",
  e: "ellipse",
  a: "arrow",
  p: "freehand",
  n: "pin",
};

const SHAPE_LABELS: Record<ShapeType, string> = {
  rectangle: "rectangle",
  ellipse: "ellipse",
  arrow: "arrow",
  freehand: "freehand stroke",
  pin: "pin",
};

interface DrawGesture {
  kind: "draw";
  tool: DrawTool;
  start: Point;
  current: Point;
  points: Point[];
}

interface MoveGesture {
  kind: "move";
  annotationId: string;
  start: Point;
  original: Annotation;
  previous: Annotation[];
  moved: boolean;
}

type Gesture = DrawGesture | MoveGesture;

interface ThemeColors {
  pinLabel: string;
  pinRing: string;
  focus: string;
  fontSans: string;
}

interface OverlayState {
  draftId: string | null;
  draft: CaptureDraft | null;
  annotations: Annotation[];
  selectedId: string | null;
  tool: ToolName;
  colorToken: ColorToken;
  undoStack: Annotation[][];
  redoStack: Annotation[][];
  gesture: Gesture | null;
  bitmap: ImageBitmap | null;
}

const state: OverlayState = {
  draftId: null,
  draft: null,
  annotations: [],
  selectedId: null,
  tool: "rectangle",
  colorToken: "red",
  undoStack: [],
  redoStack: [],
  gesture: null,
  bitmap: null,
};

function byId<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) throw new Error(`Missing element #${id}`);
  return element as T;
}

const canvas = byId<HTMLCanvasElement>("overlay-canvas");
const statusEl = byId<HTMLParagraphElement>("overlay-status");
const undoButton = byId<HTMLButtonElement>("overlay-undo");
const redoButton = byId<HTMLButtonElement>("overlay-redo");
const deleteButton = byId<HTMLButtonElement>("overlay-delete");
const closeButton = byId<HTMLButtonElement>("overlay-close");

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "Unexpected error.";
}

function showStatus(text: string, tone?: "error"): void {
  statusEl.textContent = text;
  if (tone) statusEl.dataset.tone = tone;
  else delete statusEl.dataset.tone;
}

async function send<T extends object>(message: RuntimeMessage): Promise<MessageResponse<T>> {
  try {
    return (await chrome.runtime.sendMessage(message)) as MessageResponse<T>;
  } catch (error) {
    return { ok: false, error: { code: "extension_error", message: errorMessage(error) } };
  }
}

function readToken(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

function currentColor(): string {
  return readToken(`--atrium-annotation-${state.colorToken}`);
}

function themeColors(): ThemeColors {
  return {
    pinLabel: readToken("--atrium-on-brand") || readToken("--atrium-text-inverse"),
    pinRing: readToken("--atrium-bg-panel"),
    focus: readToken("--atrium-focus-ring"),
    fontSans: readToken("--atrium-font-sans") || "sans-serif",
  };
}

function draftIdFromHash(): string | null {
  const raw = location.hash.startsWith("#") ? location.hash.slice(1) : location.hash;
  const id = new URLSearchParams(raw).get("draft");
  return id && id.trim() ? id.trim() : null;
}

// ------------------------------------------------------------------ geometry / layout

function containerSize(): { width: number; height: number } {
  const rect = canvas.getBoundingClientRect();
  return {
    width: rect.width > 0 ? rect.width : window.innerWidth,
    height: rect.height > 0 ? rect.height : window.innerHeight,
  };
}

function fitLayout(draft: CaptureDraft) {
  return computeFitLayout(
    { width: draft.media.width, height: draft.media.height },
    containerSize(),
    "contain",
  );
}

function toNormalized(event: PointerEvent): Point {
  const draft = state.draft;
  if (!draft) return { x: 0, y: 0 };
  const rect = canvas.getBoundingClientRect();
  return viewportToNormalized(
    { x: event.clientX - rect.left, y: event.clientY - rect.top },
    fitLayout(draft),
  );
}

// ------------------------------------------------------------------ rendering

function resizeCanvas(): void {
  const rect = canvas.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  const width = Math.max(1, Math.round((rect.width || window.innerWidth) * dpr));
  const height = Math.max(1, Math.round((rect.height || window.innerHeight) * dpr));
  if (canvas.width !== width) canvas.width = width;
  if (canvas.height !== height) canvas.height = height;
}

function drawOps(
  ctx: CanvasRenderingContext2D,
  ops: readonly RenderOp[],
  layoutScale: number,
  theme: ThemeColors,
): void {
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  for (const op of ops) {
    ctx.save();
    ctx.globalAlpha = op.opacity;
    ctx.strokeStyle = op.color;
    ctx.fillStyle = op.color;
    if (op.kind === "rectangle") {
      ctx.lineWidth = op.strokeWidth;
      ctx.strokeRect(op.x, op.y, op.width, op.height);
    } else if (op.kind === "ellipse") {
      ctx.lineWidth = op.strokeWidth;
      ctx.beginPath();
      ctx.ellipse(op.cx, op.cy, op.rx, op.ry, 0, 0, Math.PI * 2);
      ctx.stroke();
    } else if (op.kind === "arrow") {
      ctx.lineWidth = op.strokeWidth;
      ctx.beginPath();
      ctx.moveTo(op.from.x, op.from.y);
      ctx.lineTo(op.to.x, op.to.y);
      ctx.stroke();
      const angle = Math.atan2(op.to.y - op.from.y, op.to.x - op.from.x);
      const size = op.headSize;
      ctx.beginPath();
      ctx.moveTo(op.to.x, op.to.y);
      ctx.lineTo(
        op.to.x - size * Math.cos(angle - Math.PI / 7),
        op.to.y - size * Math.sin(angle - Math.PI / 7),
      );
      ctx.lineTo(
        op.to.x - size * Math.cos(angle + Math.PI / 7),
        op.to.y - size * Math.sin(angle + Math.PI / 7),
      );
      ctx.closePath();
      ctx.fill();
    } else if (op.kind === "freehand") {
      ctx.lineWidth = op.strokeWidth;
      const first = op.points[0];
      if (first) {
        ctx.beginPath();
        ctx.moveTo(first.x, first.y);
        for (let i = 1; i < op.points.length; i += 1) {
          const point = op.points[i]!;
          ctx.lineTo(point.x, point.y);
        }
        if (op.closed) ctx.closePath();
        ctx.stroke();
      }
    } else {
      ctx.beginPath();
      ctx.arc(op.x, op.y, op.radius, 0, Math.PI * 2);
      ctx.fill();
      if (theme.pinRing) {
        ctx.globalAlpha = op.opacity;
        ctx.strokeStyle = theme.pinRing;
        ctx.lineWidth = Math.max(1 / layoutScale, op.radius * 0.12);
        ctx.stroke();
      }
      if (theme.pinLabel) {
        ctx.globalAlpha = op.opacity;
        ctx.fillStyle = theme.pinLabel;
        const fontSize = Math.max(7, op.radius * 1.25);
        ctx.font = `600 ${fontSize}px ${theme.fontSans}`;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(String(op.number), op.x, op.y + fontSize * 0.04);
      }
    }
    ctx.restore();
  }
}

function drawSelection(
  ctx: CanvasRenderingContext2D,
  draft: CaptureDraft,
  layoutScale: number,
  theme: ThemeColors,
): void {
  if (!state.selectedId) return;
  const selected = state.annotations.find((annotation) => annotation.id === state.selectedId);
  if (!selected) return;
  const bounds = annotationBounds(selected);
  if (!bounds) return;
  const media = { width: draft.media.width, height: draft.media.height };
  const rect = normalizedRectToNatural(bounds, media);
  const minDimension = Math.min(media.width, media.height);
  const pad =
    selected.type === "pin"
      ? PIN_RADIUS_NORMALIZED * minDimension * 1.25
      : Math.max(minDimension * 0.008, 2 / Math.max(layoutScale, 1e-6));
  ctx.save();
  ctx.globalAlpha = 1;
  ctx.strokeStyle = theme.focus;
  ctx.lineWidth = 1.5 / Math.max(layoutScale, 1e-6);
  ctx.setLineDash([6 / Math.max(layoutScale, 1e-6), 4 / Math.max(layoutScale, 1e-6)]);
  ctx.strokeRect(rect.x - pad, rect.y - pad, rect.width + pad * 2, rect.height + pad * 2);
  ctx.restore();
}

function gesturePreviewAnnotation(): Annotation | null {
  const gesture = state.gesture;
  if (!gesture || gesture.kind !== "draw") return null;
  const style = {
    color: currentColor(),
    stroke_width: DEFAULT_STROKE_WIDTH,
    opacity: 0.75,
  };
  if (gesture.tool === "rectangle" || gesture.tool === "ellipse") {
    const rect = dragRect(gesture.start, gesture.current);
    if (rect.width <= 0 || rect.height <= 0) return null;
    return { id: "preview", type: gesture.tool, ...rect, style };
  }
  if (gesture.tool === "arrow") {
    if (gesture.start.x === gesture.current.x && gesture.start.y === gesture.current.y) return null;
    return { id: "preview", type: "arrow", from: gesture.start, to: gesture.current, style };
  }
  if (gesture.points.length < 2) return null;
  return { id: "preview", type: "freehand", points: gesture.points, closed: false, style };
}

function render(): void {
  const draft = state.draft;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  const dpr = window.devicePixelRatio || 1;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  if (!draft) return;
  const layout = fitLayout(draft);
  if (state.bitmap) {
    ctx.imageSmoothingEnabled = true;
    ctx.drawImage(
      state.bitmap,
      layout.offsetX * dpr,
      layout.offsetY * dpr,
      layout.displayWidth * dpr,
      layout.displayHeight * dpr,
    );
  }
  const scale = layout.scale * dpr;
  if (!Number.isFinite(scale) || scale <= 0) return;
  const theme = themeColors();
  ctx.save();
  ctx.setTransform(scale, 0, 0, scale, layout.offsetX * dpr, layout.offsetY * dpr);
  const plan = buildRenderPlan({
    width: draft.media.width,
    height: draft.media.height,
    annotations: state.annotations,
  });
  drawOps(ctx, plan.ops, layout.scale, theme);
  const preview = gesturePreviewAnnotation();
  if (preview) {
    const previewPlan = buildRenderPlan({
      width: draft.media.width,
      height: draft.media.height,
      annotations: [preview],
    });
    drawOps(ctx, previewPlan.ops, layout.scale, theme);
  }
  drawSelection(ctx, draft, layout.scale, theme);
  ctx.restore();
}

// ------------------------------------------------------------------ persistence + history

function pushUndo(previous: Annotation[]): void {
  state.undoStack.push(previous);
  if (state.undoStack.length > MAX_HISTORY) state.undoStack.shift();
}

async function persistAnnotations(annotations: Annotation[]): Promise<void> {
  const draft = state.draft;
  if (!draft) return;
  const response = await send<{ draft: CaptureDraft }>({
    type: MSG.draftSetAnnotations,
    draftId: draft.draft_id,
    annotations,
  });
  if (!response.ok) {
    showStatus(`Could not save annotations: ${response.error.message}`, "error");
    return;
  }
  state.draft = response.draft;
}

function commitAnnotations(next: Annotation[], history: boolean): void {
  if (history) {
    pushUndo(state.annotations);
    state.redoStack = [];
  }
  state.annotations = next;
  render();
  updateToolbar();
  void persistAnnotations(next);
}

function undo(): void {
  const previous = state.undoStack.pop();
  if (!previous) return;
  state.redoStack.push(state.annotations);
  state.annotations = previous;
  if (!previous.some((annotation) => annotation.id === state.selectedId)) state.selectedId = null;
  render();
  updateToolbar();
  void persistAnnotations(previous);
}

function redo(): void {
  const next = state.redoStack.pop();
  if (!next) return;
  state.undoStack.push(state.annotations);
  state.annotations = next;
  if (!next.some((annotation) => annotation.id === state.selectedId)) state.selectedId = null;
  render();
  updateToolbar();
  void persistAnnotations(next);
}

function deleteSelected(): void {
  if (!state.selectedId) return;
  const next = state.annotations.filter((annotation) => annotation.id !== state.selectedId);
  if (next.length === state.annotations.length) return;
  state.selectedId = null;
  commitAnnotations(next, true);
}

// ------------------------------------------------------------------ pointer + keyboard

function setTool(tool: ToolName): void {
  state.tool = tool;
  state.gesture = null;
  updateToolbar();
  render();
}

function cancelGesture(): void {
  const gesture = state.gesture;
  if (!gesture) return;
  if (gesture.kind === "move") state.annotations = gesture.previous;
  state.gesture = null;
  render();
  updateToolbar();
}

function onPointerDown(event: PointerEvent): void {
  if (event.button !== 0 || !state.draft) return;
  const point = toNormalized(event);
  if (state.tool === "select") {
    const hit = hitTestAnnotations(state.annotations, point, SELECT_TOLERANCE);
    state.selectedId = hit?.id ?? null;
    if (hit) {
      state.gesture = {
        kind: "move",
        annotationId: hit.id,
        start: point,
        original: hit,
        previous: state.annotations,
        moved: false,
      };
      canvas.setPointerCapture(event.pointerId);
    }
    render();
    updateToolbar();
    return;
  }
  if (state.tool === "pin") {
    try {
      const annotation = createAnnotationForDraft(
        state.draft,
        { type: "pin", point },
        { color: currentColor() },
      );
      state.selectedId = annotation.id;
      commitAnnotations([...state.annotations, annotation], true);
    } catch (error) {
      showStatus(errorMessage(error), "error");
    }
    return;
  }
  state.gesture = {
    kind: "draw",
    tool: state.tool,
    start: point,
    current: point,
    points: [point],
  };
  state.selectedId = null;
  canvas.setPointerCapture(event.pointerId);
  render();
  updateToolbar();
}

function onPointerMove(event: PointerEvent): void {
  const gesture = state.gesture;
  if (!gesture || !state.draft) return;
  const point = toNormalized(event);
  if (gesture.kind === "move") {
    const dx = point.x - gesture.start.x;
    const dy = point.y - gesture.start.y;
    if (!gesture.moved && dx === 0 && dy === 0) return;
    const moved = translateAnnotation(gesture.original, dx, dy);
    state.annotations = state.annotations.map((annotation) =>
      annotation.id === gesture.annotationId ? moved : annotation,
    );
    gesture.moved = true;
  } else {
    gesture.current = point;
    if (gesture.tool === "freehand") {
      const last = gesture.points[gesture.points.length - 1];
      if (
        (!last || Math.hypot(point.x - last.x, point.y - last.y) >= FREEHAND_SAMPLE_DISTANCE) &&
        gesture.points.length < MAX_FREEHAND_POINTS
      ) {
        gesture.points.push(point);
      }
    }
  }
  render();
}

function finishPointer(event: PointerEvent, cancelled: boolean): void {
  const gesture = state.gesture;
  if (!gesture) return;
  state.gesture = null;
  try {
    if (canvas.hasPointerCapture(event.pointerId)) canvas.releasePointerCapture(event.pointerId);
  } catch {
    // capture may already be released
  }
  const draft = state.draft;
  if (!draft) {
    render();
    return;
  }
  if (gesture.kind === "move") {
    if (cancelled) {
      state.annotations = gesture.previous;
    } else if (gesture.moved) {
      pushUndo(gesture.previous);
      state.redoStack = [];
      void persistAnnotations(state.annotations);
    }
    render();
    updateToolbar();
    return;
  }
  if (cancelled) {
    render();
    return;
  }
  try {
    let shape: DrawShapeInput | null = null;
    if (gesture.tool === "rectangle" || gesture.tool === "ellipse") {
      const rect = dragRect(gesture.start, gesture.current);
      if (rect.width >= MIN_RECT_SIZE && rect.height >= MIN_RECT_SIZE) {
        shape = { type: gesture.tool, start: gesture.start, end: gesture.current };
      }
    } else if (gesture.tool === "arrow") {
      const length = Math.hypot(
        gesture.current.x - gesture.start.x,
        gesture.current.y - gesture.start.y,
      );
      if (length >= MIN_ARROW_LENGTH) {
        shape = { type: "arrow", from: gesture.start, to: gesture.current };
      }
    } else if (gesture.tool === "freehand") {
      if (gesture.points.length >= 2) {
        const simplified = simplifyPolyline(gesture.points, FREEHAND_SIMPLIFY_TOLERANCE);
        shape = {
          type: "freehand",
          points: simplified.length >= 2 ? simplified : gesture.points,
          closed: false,
        };
      }
    }
    if (!shape) {
      render();
      return;
    }
    const annotation = createAnnotationForDraft(draft, shape, { color: currentColor() });
    state.selectedId = annotation.id;
    showStatus(`Added ${SHAPE_LABELS[annotation.type]}.`);
    commitAnnotations([...state.annotations, annotation], true);
  } catch (error) {
    showStatus(errorMessage(error), "error");
    render();
    updateToolbar();
  }
}

function onKeyDown(event: KeyboardEvent): void {
  if (event.altKey) return;
  const key = event.key.toLowerCase();
  if (event.ctrlKey || event.metaKey) {
    if (key === "z") {
      event.preventDefault();
      if (event.shiftKey) redo();
      else undo();
      return;
    }
    if (key === "y") {
      event.preventDefault();
      redo();
      return;
    }
    return;
  }
  if (key === "escape") {
    if (state.gesture) {
      cancelGesture();
    } else if (state.selectedId) {
      state.selectedId = null;
      render();
      updateToolbar();
    }
    return;
  }
  if (key === "delete" || key === "backspace") {
    event.preventDefault();
    deleteSelected();
    return;
  }
  const tool = TOOL_KEYS[key];
  if (tool) {
    event.preventDefault();
    setTool(tool);
  }
}

async function closeOverlay(): Promise<void> {
  const draft = state.draft;
  if (!draft) {
    showStatus("No draft is loaded.", "error");
    return;
  }
  const response = await send<{ closed: boolean }>({
    type: MSG.overlayClose,
    draftId: draft.draft_id,
  });
  if (!response.ok) {
    showStatus(response.error.message, "error");
    return;
  }
  showStatus("Closing overlay…");
}

// ------------------------------------------------------------------ toolbar wiring

function updateToolbar(): void {
  document.querySelectorAll<HTMLButtonElement>("[data-tool]").forEach((button) => {
    const active = button.dataset.tool === state.tool;
    button.classList.toggle("is-active", active);
    button.setAttribute("aria-pressed", active ? "true" : "false");
  });
  document.querySelectorAll<HTMLButtonElement>("[data-color-token]").forEach((button) => {
    const active = button.dataset.colorToken === state.colorToken;
    button.classList.toggle("is-active", active);
    button.setAttribute("aria-pressed", active ? "true" : "false");
  });
  undoButton.disabled = state.undoStack.length === 0;
  redoButton.disabled = state.redoStack.length === 0;
  deleteButton.disabled =
    !state.selectedId || !state.annotations.some((item) => item.id === state.selectedId);
  canvas.classList.toggle("is-select", state.tool === "select");
  canvas.classList.toggle("is-draw", state.tool !== "select");
}

function bindUi(): void {
  document.querySelectorAll<HTMLButtonElement>("[data-tool]").forEach((button) => {
    button.addEventListener("click", () => {
      const tool = button.dataset.tool as ToolName | undefined;
      if (tool) setTool(tool);
    });
  });
  document.querySelectorAll<HTMLButtonElement>("[data-color-token]").forEach((button) => {
    button.addEventListener("click", () => {
      const token = button.dataset.colorToken as ColorToken | undefined;
      if (token) {
        state.colorToken = token;
        updateToolbar();
        render();
      }
    });
  });
  undoButton.addEventListener("click", undo);
  redoButton.addEventListener("click", redo);
  deleteButton.addEventListener("click", deleteSelected);
  closeButton.addEventListener("click", () => {
    void closeOverlay();
  });
  canvas.addEventListener("pointerdown", onPointerDown);
  canvas.addEventListener("pointermove", onPointerMove);
  canvas.addEventListener("pointerup", (event) => finishPointer(event, false));
  canvas.addEventListener("pointercancel", (event) => finishPointer(event, true));
  window.addEventListener("keydown", onKeyDown);
  window.addEventListener("resize", () => {
    resizeCanvas();
    render();
  });
  window.addEventListener("storage", (event) => {
    if (event.key === THEME_STORAGE_KEY) render();
  });
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) {
      resizeCanvas();
      render();
    }
  });
}

async function loadBitmap(dataUrl: string): Promise<void> {
  try {
    const blob = pngDataUrlToBlob(dataUrl);
    state.bitmap = await createImageBitmap(blob);
  } catch {
    state.bitmap = null;
    showStatus("Screenshot preview failed to load; annotations still use the media bounds.", "error");
  }
}

async function boot(): Promise<void> {
  bindUi();
  updateToolbar();
  const draftId = draftIdFromHash();
  if (!draftId) {
    showStatus("Missing draft id in overlay URL.", "error");
    return;
  }
  const response = await send<{ draft: CaptureDraft }>({ type: MSG.draftGet, draftId });
  if (!response.ok) {
    showStatus(response.error.message, "error");
    return;
  }
  state.draftId = draftId;
  state.draft = response.draft;
  state.annotations = response.draft.annotations;
  await loadBitmap(response.draft.image_data_url);
  resizeCanvas();
  updateToolbar();
  render();
  canvas.focus();
}

void boot().catch((error: unknown) => {
  showStatus(errorMessage(error), "error");
});

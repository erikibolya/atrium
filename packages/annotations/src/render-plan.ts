/**
 * Pure geometry -> natural-pixel render instructions for the annotated PNG / overlay renderer.
 * No canvas dependency: extension overlay and desktop capture consume the same plan.
 */
import { boundsOfAnnotations } from "./geometry.js";
import type { Annotation, Point, Rect } from "./types.js";

/** Pin badge radius as a fraction of min(media.width, media.height). */
export const PIN_RADIUS_FRACTION = 0.012;
/** Arrowhead length as a fraction of min(media.width, media.height). */
export const ARROW_HEAD_FRACTION = 0.016;

export interface RenderPlanOptions {
  width: number;
  height: number;
  annotations: readonly Annotation[];
  pinRadiusFraction?: number;
  arrowHeadFraction?: number;
  /** Optional video playback time filter (integer ms); uses annotationVisibleAt semantics. */
  includeAnnotation?: (annotation: Annotation) => boolean;
}

export interface RenderRectOp {
  kind: "rectangle";
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
  color: string;
  opacity: number;
  strokeWidth: number;
}

export interface RenderEllipseOp {
  kind: "ellipse";
  id: string;
  cx: number;
  cy: number;
  rx: number;
  ry: number;
  color: string;
  opacity: number;
  strokeWidth: number;
}

export interface RenderArrowOp {
  kind: "arrow";
  id: string;
  from: Point;
  to: Point;
  headSize: number;
  color: string;
  opacity: number;
  strokeWidth: number;
}

export interface RenderFreehandOp {
  kind: "freehand";
  id: string;
  points: Point[];
  closed: boolean;
  color: string;
  opacity: number;
  strokeWidth: number;
}

export interface RenderPinOp {
  kind: "pin";
  id: string;
  x: number;
  y: number;
  radius: number;
  number: number;
  color: string;
  opacity: number;
}

export type RenderOp =
  | RenderRectOp
  | RenderEllipseOp
  | RenderArrowOp
  | RenderFreehandOp
  | RenderPinOp;

export interface RenderPlan {
  width: number;
  height: number;
  ops: RenderOp[];
}

function requirePositive(value: number, label: string): void {
  if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${label} must be a positive finite number.`);
  }
}

function requireNonNegative(value: number, label: string): void {
  if (typeof value !== "number" || !Number.isFinite(value) || value < 0) {
    throw new RangeError(`${label} must be a non-negative finite number.`);
  }
}

/**
 * Convert normalized annotations to natural-pixel drawing instructions. The plan is in natural
 * media pixels; a renderer scales/translates for the canvas. Pin label text color is deliberately
 * not part of the plan — renderers choose a theme token (e.g. `--atrium-on-brand`).
 */
export function buildRenderPlan(options: RenderPlanOptions): RenderPlan {
  const { width, height, annotations } = options;
  requirePositive(width, "width");
  requirePositive(height, "height");
  const pinFraction = options.pinRadiusFraction ?? PIN_RADIUS_FRACTION;
  const arrowFraction = options.arrowHeadFraction ?? ARROW_HEAD_FRACTION;
  requireNonNegative(pinFraction, "pinRadiusFraction");
  requireNonNegative(arrowFraction, "arrowHeadFraction");
  const minDimension = Math.min(width, height);
  const ops: RenderOp[] = [];

  for (const annotation of annotations) {
    if (options.includeAnnotation && !options.includeAnnotation(annotation)) continue;
    const style = annotation.style;
    const strokeWidth = style.stroke_width * minDimension;
    switch (annotation.type) {
      case "rectangle":
        ops.push({
          kind: "rectangle",
          id: annotation.id,
          x: annotation.x * width,
          y: annotation.y * height,
          width: annotation.width * width,
          height: annotation.height * height,
          color: style.color,
          opacity: style.opacity,
          strokeWidth,
        });
        break;
      case "ellipse":
        ops.push({
          kind: "ellipse",
          id: annotation.id,
          cx: (annotation.x + annotation.width / 2) * width,
          cy: (annotation.y + annotation.height / 2) * height,
          rx: (annotation.width / 2) * width,
          ry: (annotation.height / 2) * height,
          color: style.color,
          opacity: style.opacity,
          strokeWidth,
        });
        break;
      case "arrow":
        ops.push({
          kind: "arrow",
          id: annotation.id,
          from: { x: annotation.from.x * width, y: annotation.from.y * height },
          to: { x: annotation.to.x * width, y: annotation.to.y * height },
          headSize: arrowFraction * minDimension,
          color: style.color,
          opacity: style.opacity,
          strokeWidth,
        });
        break;
      case "freehand":
        ops.push({
          kind: "freehand",
          id: annotation.id,
          points: annotation.points.map((p) => ({ x: p.x * width, y: p.y * height })),
          closed: annotation.closed,
          color: style.color,
          opacity: style.opacity,
          strokeWidth,
        });
        break;
      case "pin":
        ops.push({
          kind: "pin",
          id: annotation.id,
          x: annotation.x * width,
          y: annotation.y * height,
          radius: pinFraction * minDimension,
          number: annotation.number,
          color: style.color,
          opacity: style.opacity,
        });
        break;
    }
  }
  return { width, height, ops };
}

/** Natural-pixel bounding box of all annotations, expanded by padding and clamped to media. */
export function renderBoundsPx(
  annotations: readonly Annotation[],
  width: number,
  height: number,
  paddingPx: number = 0,
): Rect | null {
  requirePositive(width, "width");
  requirePositive(height, "height");
  requireNonNegative(paddingPx, "paddingPx");
  const bounds = boundsOfAnnotations(annotations);
  if (!bounds) return null;
  const left = Math.max(0, bounds.x * width - paddingPx);
  const top = Math.max(0, bounds.y * height - paddingPx);
  const right = Math.min(width, (bounds.x + bounds.width) * width + paddingPx);
  const bottom = Math.min(height, (bounds.y + bounds.height) * height + paddingPx);
  return { x: left, y: top, width: Math.max(0, right - left), height: Math.max(0, bottom - top) };
}

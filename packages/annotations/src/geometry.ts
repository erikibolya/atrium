/**
 * Pure geometry helpers for normalized capture coordinates (docs/CONTRACTS.md §8).
 * All annotation coordinates are [0,1] relative to natural media pixels, origin top-left,
 * x right, y down. No DOM or canvas dependency.
 */
import type { Annotation, Point, Rect } from "./types.js";

export interface Size {
  width: number;
  height: number;
}

export type FitMode = "contain" | "cover";

/** Placement of the natural media inside a CSS-pixel container. */
export interface FitLayout {
  mode: FitMode;
  /** CSS pixels per natural pixel. */
  scale: number;
  offsetX: number;
  offsetY: number;
  displayWidth: number;
  displayHeight: number;
}

export const PIN_RADIUS_NORMALIZED = 0.012;

function requireSize(size: Size, label: string): void {
  if (
    !size ||
    typeof size.width !== "number" ||
    !Number.isFinite(size.width) ||
    typeof size.height !== "number" ||
    !Number.isFinite(size.height) ||
    size.width <= 0 ||
    size.height <= 0
  ) {
    throw new RangeError(`${label} width and height must be positive finite numbers.`);
  }
}

/** Clamp to [0,1]; non-finite input becomes 0 so pointer math never yields NaN. */
export function clamp01(value: number): number {
  if (Number.isNaN(value)) return 0;
  if (value <= 0) return 0;
  if (value >= 1) return 1;
  return value;
}

export function clampPoint(point: Point): Point {
  return { x: clamp01(point.x), y: clamp01(point.y) };
}

/** Build a sorted normalized rectangle from two drag points (clamped to [0,1]). */
export function dragRect(start: Point, end: Point): Rect {
  const x1 = clamp01(start.x);
  const y1 = clamp01(start.y);
  const x2 = clamp01(end.x);
  const y2 = clamp01(end.y);
  return {
    x: Math.min(x1, x2),
    y: Math.min(y1, y2),
    width: Math.abs(x2 - x1),
    height: Math.abs(y2 - y1),
  };
}

function clampNormalized(value: number): number {
  return clamp01(value);
}

/** Natural pixel point -> normalized [0,1] point (clamped by default). */
export function naturalToNormalized(
  point: Point,
  natural: Size,
  options: { clamp?: boolean } = {},
): Point {
  requireSize(natural, "natural");
  const x = point.x / natural.width;
  const y = point.y / natural.height;
  const clamp = options.clamp ?? true;
  return clamp ? { x: clampNormalized(x), y: clampNormalized(y) } : { x, y };
}

/** Normalized [0,1] point -> natural pixel point. */
export function normalizedToNatural(point: Point, natural: Size): Point {
  requireSize(natural, "natural");
  return { x: point.x * natural.width, y: point.y * natural.height };
}

/** Natural pixel rectangle -> normalized rectangle (clamped by default). */
export function naturalRectToNormalized(
  rect: Rect,
  natural: Size,
  options: { clamp?: boolean } = {},
): Rect {
  requireSize(natural, "natural");
  const clamp = options.clamp ?? true;
  const topLeft = naturalToNormalized({ x: rect.x, y: rect.y }, natural, { clamp });
  const width = rect.width / natural.width;
  const height = rect.height / natural.height;
  if (!clamp) return { x: topLeft.x, y: topLeft.y, width, height };
  return {
    x: topLeft.x,
    y: topLeft.y,
    width: Math.max(0, Math.min(width, 1 - topLeft.x)),
    height: Math.max(0, Math.min(height, 1 - topLeft.y)),
  };
}

/** Normalized rectangle -> natural pixel rectangle. */
export function normalizedRectToNatural(rect: Rect, natural: Size): Rect {
  requireSize(natural, "natural");
  return {
    x: rect.x * natural.width,
    y: rect.y * natural.height,
    width: rect.width * natural.width,
    height: rect.height * natural.height,
  };
}

/** Fit natural media dimensions into a container (contain = letterbox, cover = fill/crop). */
export function computeFitLayout(
  media: Size,
  container: Size,
  mode: FitMode = "contain",
): FitLayout {
  requireSize(media, "media");
  requireSize(container, "container");
  const scaleX = container.width / media.width;
  const scaleY = container.height / media.height;
  const scale = mode === "cover" ? Math.max(scaleX, scaleY) : Math.min(scaleX, scaleY);
  const displayWidth = media.width * scale;
  const displayHeight = media.height * scale;
  return {
    mode,
    scale,
    offsetX: (container.width - displayWidth) / 2,
    offsetY: (container.height - displayHeight) / 2,
    displayWidth,
    displayHeight,
  };
}

/** Normalized point -> container CSS pixel point using a fit layout. */
export function normalizedToViewport(point: Point, layout: FitLayout): Point {
  return {
    x: layout.offsetX + point.x * layout.displayWidth,
    y: layout.offsetY + point.y * layout.displayHeight,
  };
}

/** Container CSS pixel point -> normalized point (clamped by default during pointer drags). */
export function viewportToNormalized(
  point: Point,
  layout: FitLayout,
  options: { clamp?: boolean } = {},
): Point {
  if (
    !Number.isFinite(layout.displayWidth) ||
    !Number.isFinite(layout.displayHeight) ||
    layout.displayWidth <= 0 ||
    layout.displayHeight <= 0
  ) {
    throw new RangeError("layout display dimensions must be positive finite numbers.");
  }
  const x = (point.x - layout.offsetX) / layout.displayWidth;
  const y = (point.y - layout.offsetY) / layout.displayHeight;
  const clamp = options.clamp ?? true;
  return clamp ? { x: clamp01(x), y: clamp01(y) } : { x, y };
}

/**
 * Stroke width in container CSS pixels for a resolution-independent style stroke_width.
 * stroke_width is a fraction of min(natural width, natural height).
 */
export function strokeWidthPx(
  strokeWidth: number,
  media: Size,
  layout?: Pick<FitLayout, "scale">,
): number {
  requireSize(media, "media");
  const scale = layout ? layout.scale : 1;
  return strokeWidth * Math.min(media.width, media.height) * scale;
}

/** Axis-aligned normalized bounding box of an annotation, or null when empty. */
export function annotationBounds(annotation: Annotation): Rect | null {
  switch (annotation.type) {
    case "rectangle":
    case "ellipse":
      return {
        x: annotation.x,
        y: annotation.y,
        width: annotation.width,
        height: annotation.height,
      };
    case "arrow": {
      const from = annotation.from;
      const to = annotation.to;
      const x = Math.min(from.x, to.x);
      const y = Math.min(from.y, to.y);
      return {
        x,
        y,
        width: Math.abs(to.x - from.x),
        height: Math.abs(to.y - from.y),
      };
    }
    case "freehand": {
      if (annotation.points.length === 0) return null;
      let minX = Infinity;
      let minY = Infinity;
      let maxX = -Infinity;
      let maxY = -Infinity;
      for (const point of annotation.points) {
        if (point.x < minX) minX = point.x;
        if (point.y < minY) minY = point.y;
        if (point.x > maxX) maxX = point.x;
        if (point.y > maxY) maxY = point.y;
      }
      return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
    }
    case "pin":
      return { x: annotation.x, y: annotation.y, width: 0, height: 0 };
  }
}

/** Union of the bounding boxes of all annotations, or null when the list is empty. */
export function boundsOfAnnotations(annotations: readonly Annotation[]): Rect | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  let found = false;
  for (const annotation of annotations) {
    const bounds = annotationBounds(annotation);
    if (!bounds) continue;
    found = true;
    if (bounds.x < minX) minX = bounds.x;
    if (bounds.y < minY) minY = bounds.y;
    if (bounds.x + bounds.width > maxX) maxX = bounds.x + bounds.width;
    if (bounds.y + bounds.height > maxY) maxY = bounds.y + bounds.height;
  }
  if (!found) return null;
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
}

/** Shortest distance from point p to segment a-b. */
export function distancePointToSegment(p: Point, a: Point, b: Point): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const lengthSq = dx * dx + dy * dy;
  if (lengthSq === 0) return Math.hypot(p.x - a.x, p.y - a.y);
  const t = Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / lengthSq));
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
}

/**
 * Hit test a normalized point against one annotation with a normalized tolerance (default 0.01
 * of the natural media's shorter side is a good UI default; tests use explicit values).
 */
export function hitTestAnnotation(
  annotation: Annotation,
  point: Point,
  tolerance: number = 0.01,
): boolean {
  if (!Number.isFinite(tolerance) || tolerance < 0) {
    throw new RangeError("tolerance must be a non-negative finite number.");
  }
  switch (annotation.type) {
    case "rectangle": {
      const x = annotation.x;
      const y = annotation.y;
      return (
        point.x >= x - tolerance &&
        point.x <= x + annotation.width + tolerance &&
        point.y >= y - tolerance &&
        point.y <= y + annotation.height + tolerance
      );
    }
    case "ellipse": {
      const rx = annotation.width / 2 + tolerance;
      const ry = annotation.height / 2 + tolerance;
      if (rx <= 0 || ry <= 0) return false;
      const cx = annotation.x + annotation.width / 2;
      const cy = annotation.y + annotation.height / 2;
      const dx = (point.x - cx) / rx;
      const dy = (point.y - cy) / ry;
      // Small epsilon absorbs float error on the exact boundary of the ellipse.
      return dx * dx + dy * dy <= 1 + 1e-9;
    }
    case "arrow":
      return distancePointToSegment(point, annotation.from, annotation.to) <= tolerance;
    case "freehand": {
      const points = annotation.points;
      if (points.length === 1) {
        return Math.hypot(point.x - points[0]!.x, point.y - points[0]!.y) <= tolerance;
      }
      for (let i = 1; i < points.length; i += 1) {
        if (distancePointToSegment(point, points[i - 1]!, points[i]!) <= tolerance) return true;
      }
      if (annotation.closed && points.length > 2) {
        return distancePointToSegment(point, points[points.length - 1]!, points[0]!) <= tolerance;
      }
      return false;
    }
    case "pin": {
      const radius = Math.max(tolerance, PIN_RADIUS_NORMALIZED);
      return Math.hypot(point.x - annotation.x, point.y - annotation.y) <= radius;
    }
  }
}

/** Topmost annotation under a normalized point (last in creation order wins). */
export function hitTestAnnotations(
  annotations: readonly Annotation[],
  point: Point,
  tolerance: number = 0.01,
): Annotation | null {
  for (let i = annotations.length - 1; i >= 0; i -= 1) {
    const annotation = annotations[i]!;
    if (hitTestAnnotation(annotation, point, tolerance)) return annotation;
  }
  return null;
}

function clampAnnotationGeometry(annotation: Annotation): Annotation {
  switch (annotation.type) {
    case "rectangle":
    case "ellipse": {
      const x = clamp01(annotation.x);
      const y = clamp01(annotation.y);
      return {
        ...annotation,
        x,
        y,
        width: Math.max(0, Math.min(annotation.width, 1 - x)),
        height: Math.max(0, Math.min(annotation.height, 1 - y)),
      };
    }
    case "arrow":
      return { ...annotation, from: clampPoint(annotation.from), to: clampPoint(annotation.to) };
    case "freehand":
      return { ...annotation, points: annotation.points.map(clampPoint) };
    case "pin":
      return { ...annotation, x: clamp01(annotation.x), y: clamp01(annotation.y) };
  }
}

/** Return a copy with all coordinates clamped to [0,1] (rect/ellipse shrink to fit). */
export function clampAnnotation(annotation: Annotation): Annotation {
  return clampAnnotationGeometry(annotation);
}

/**
 * Translate an annotation by a normalized delta, clamping the delta so the shape's bounding box
 * stays within [0,1]. Returns a new annotation; the input is not mutated.
 */
export function translateAnnotation(annotation: Annotation, dx: number, dy: number): Annotation {
  if (!Number.isFinite(dx) || !Number.isFinite(dy)) {
    throw new RangeError("dx and dy must be finite numbers.");
  }
  const bounds = annotationBounds(annotation);
  if (!bounds) return annotation;
  const minDx = -bounds.x;
  const maxDx = 1 - (bounds.x + bounds.width);
  const minDy = -bounds.y;
  const maxDy = 1 - (bounds.y + bounds.height);
  const moveX = Math.min(maxDx, Math.max(minDx, dx));
  const moveY = Math.min(maxDy, Math.max(minDy, dy));
  switch (annotation.type) {
    case "rectangle":
    case "ellipse":
      return { ...annotation, x: annotation.x + moveX, y: annotation.y + moveY };
    case "arrow":
      return {
        ...annotation,
        from: { x: annotation.from.x + moveX, y: annotation.from.y + moveY },
        to: { x: annotation.to.x + moveX, y: annotation.to.y + moveY },
      };
    case "freehand":
      return {
        ...annotation,
        points: annotation.points.map((p) => ({ x: p.x + moveX, y: p.y + moveY })),
      };
    case "pin":
      return { ...annotation, x: annotation.x + moveX, y: annotation.y + moveY };
  }
}

/** Next numbered pin value: max existing pin number + 1 (stable across reorder/delete), min 1. */
export function nextPinNumber(annotations: readonly Annotation[]): number {
  let max = 0;
  for (const annotation of annotations) {
    if (annotation.type === "pin" && Number.isInteger(annotation.number) && annotation.number > max) {
      max = annotation.number;
    }
  }
  return max + 1;
}

function perpendicularDistance(p: Point, a: Point, b: Point): number {
  return distancePointToSegment(p, a, b);
}

/** Ramer-Douglas-Peucker simplification for normalized polylines; endpoints are preserved. */
export function simplifyPolyline(points: readonly Point[], tolerance: number): Point[] {
  if (!Number.isFinite(tolerance) || tolerance < 0) {
    throw new RangeError("tolerance must be a non-negative finite number.");
  }
  if (points.length <= 2) return points.map((p) => ({ x: p.x, y: p.y }));
  const keep = new Array<boolean>(points.length).fill(false);
  keep[0] = true;
  keep[points.length - 1] = true;
  const stack: Array<[number, number]> = [[0, points.length - 1]];
  while (stack.length > 0) {
    const [first, last] = stack.pop()!;
    let maxDistance = 0;
    let index = -1;
    const a = points[first]!;
    const b = points[last]!;
    for (let i = first + 1; i < last; i += 1) {
      const distance = perpendicularDistance(points[i]!, a, b);
      if (distance > maxDistance) {
        maxDistance = distance;
        index = i;
      }
    }
    if (index !== -1 && maxDistance > tolerance) {
      keep[index] = true;
      stack.push([first, index], [index, last]);
    }
  }
  const result: Point[] = [];
  for (let i = 0; i < points.length; i += 1) {
    if (keep[i]) result.push({ x: points[i]!.x, y: points[i]!.y });
  }
  return result;
}

/**
 * Pure zoom/pan view transform for the overlay canvas. Keeps normalized annotation coordinates
 * independent of the display transform: pointer positions are mapped through the zoomed
 * `FitLayout` before conversion to [0,1].
 */
import {
  computeFitLayout,
  viewportToNormalized,
  type FitLayout,
  type Point,
} from "@atrium/annotations";

export interface ViewTransform {
  /** 1 = fit-to-screen; up to MAX_OVERLAY_ZOOM. */
  zoom: number;
  /** Offset in CSS pixels relative to the fit layout origin. */
  panX: number;
  panY: number;
}

export interface ContainerSize {
  width: number;
  height: number;
}

export interface MediaSize {
  width: number;
  height: number;
}

export const MIN_OVERLAY_ZOOM = 1;
export const MAX_OVERLAY_ZOOM = 6;
export const ZOOM_STEP = 1.25;

export function resetViewTransform(): ViewTransform {
  return { zoom: 1, panX: 0, panY: 0 };
}

export function clampZoom(zoom: number): number {
  if (!Number.isFinite(zoom)) return MIN_OVERLAY_ZOOM;
  return Math.min(MAX_OVERLAY_ZOOM, Math.max(MIN_OVERLAY_ZOOM, zoom));
}

export function baseFitLayout(media: MediaSize, container: ContainerSize): FitLayout {
  return computeFitLayout(media, container, "contain");
}

function clampPanAxis(
  baseOffset: number,
  baseDisplay: number,
  containerSize: number,
  zoom: number,
  pan: number,
): number {
  const scaled = baseDisplay * zoom;
  let offset: number;
  if (scaled <= containerSize) {
    offset = (containerSize - scaled) / 2;
  } else {
    const minOffset = containerSize - scaled;
    offset = Math.min(0, Math.max(minOffset, baseOffset + pan));
  }
  return offset - baseOffset;
}

export function clampPan(
  base: FitLayout,
  container: ContainerSize,
  view: ViewTransform,
): ViewTransform {
  const zoom = clampZoom(view.zoom);
  return {
    zoom,
    panX: clampPanAxis(base.offsetX, base.displayWidth, container.width, zoom, view.panX),
    panY: clampPanAxis(base.offsetY, base.displayHeight, container.height, zoom, view.panY),
  };
}

/** Layout describing where the natural media is drawn in the container under zoom/pan. */
export function viewLayout(base: FitLayout, view: ViewTransform): FitLayout {
  const zoom = clampZoom(view.zoom);
  return {
    mode: base.mode,
    scale: base.scale * zoom,
    offsetX: base.offsetX + view.panX,
    offsetY: base.offsetY + view.panY,
    displayWidth: base.displayWidth * zoom,
    displayHeight: base.displayHeight * zoom,
  };
}

/** Zoom around a container-space anchor (cursor or center), keeping that point fixed. */
export function zoomAtPoint(
  media: MediaSize,
  container: ContainerSize,
  view: ViewTransform,
  anchor: Point,
  factor: number,
): ViewTransform {
  const base = baseFitLayout(media, container);
  const current = viewLayout(base, view);
  const norm = viewportToNormalized(anchor, current);
  const zoom = clampZoom(clampZoom(view.zoom) * factor);
  const targetX = anchor.x - norm.x * base.displayWidth * zoom;
  const targetY = anchor.y - norm.y * base.displayHeight * zoom;
  return clampPan(
    base,
    container,
    {
      zoom,
      panX: targetX - base.offsetX,
      panY: targetY - base.offsetY,
    },
  );
}

export function zoomByStep(
  media: MediaSize,
  container: ContainerSize,
  view: ViewTransform,
  direction: 1 | -1,
): ViewTransform {
  const center = { x: container.width / 2, y: container.height / 2 };
  const factor = direction > 0 ? ZOOM_STEP : 1 / ZOOM_STEP;
  if (clampZoom(view.zoom * factor) === MIN_OVERLAY_ZOOM) return resetViewTransform();
  return zoomAtPoint(media, container, view, center, factor);
}

export function panBy(
  media: MediaSize,
  container: ContainerSize,
  view: ViewTransform,
  dx: number,
  dy: number,
): ViewTransform {
  const base = baseFitLayout(media, container);
  return clampPan(base, container, {
    zoom: view.zoom,
    panX: view.panX + dx,
    panY: view.panY + dy,
  });
}

/** Map a container-space pointer position to a normalized [0,1] media coordinate. */
export function viewportPointToNormalized(
  media: MediaSize,
  container: ContainerSize,
  view: ViewTransform,
  point: Point,
): Point {
  return viewportToNormalized(point, viewLayout(baseFitLayout(media, container), view));
}

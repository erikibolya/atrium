import test from "node:test";
import assert from "node:assert/strict";
import {
  MAX_OVERLAY_ZOOM,
  MIN_OVERLAY_ZOOM,
  baseFitLayout,
  clampZoom,
  panBy,
  resetViewTransform,
  viewLayout,
  viewportPointToNormalized,
  zoomAtPoint,
  zoomByStep,
} from "../src/lib/overlay-transform.ts";

const media = { width: 1440, height: 900 };
const container = { width: 1200, height: 800 };

test("base fit layout centers the media and viewLayout scales by zoom/pan", () => {
  const base = baseFitLayout(media, container);
  assert.ok(base.scale > 0);
  assert.ok(base.displayWidth <= container.width + 1e-9);
  assert.ok(base.displayHeight <= container.height + 1e-9);
  const view = resetViewTransform();
  assert.deepEqual(view, { zoom: 1, panX: 0, panY: 0 });
  assert.deepEqual(viewLayout(base, view), base);
  const zoomed = viewLayout(base, { zoom: 2, panX: 10, panY: -5 });
  assert.equal(zoomed.scale, base.scale * 2);
  assert.equal(zoomed.displayWidth, base.displayWidth * 2);
  assert.equal(zoomed.offsetX, base.offsetX + 10);
  assert.equal(zoomed.offsetY, base.offsetY - 5);
  assert.equal(clampZoom(0), MIN_OVERLAY_ZOOM);
  assert.equal(clampZoom(999), MAX_OVERLAY_ZOOM);
  assert.equal(clampZoom(Number.NaN), MIN_OVERLAY_ZOOM);
});

test("zoomAtPoint keeps the normalized coordinate under the anchor fixed", () => {
  const start = resetViewTransform();
  const anchor = { x: 720, y: 340 };
  const before = viewportPointToNormalized(media, container, start, anchor);
  const zoomed = zoomAtPoint(media, container, start, anchor, 2);
  assert.equal(zoomed.zoom, 2);
  const after = viewportPointToNormalized(media, container, zoomed, anchor);
  assert.ok(Math.abs(after.x - before.x) < 1e-6, `${after.x} vs ${before.x}`);
  assert.ok(Math.abs(after.y - before.y) < 1e-6, `${after.y} vs ${before.y}`);
  // Zooming out clamps back to fit.
  const out = zoomAtPoint(media, container, zoomed, anchor, 0.01);
  assert.equal(out.zoom, MIN_OVERLAY_ZOOM);
  // Zooming beyond max clamps.
  const maxed = zoomAtPoint(media, container, zoomed, anchor, 100);
  assert.equal(maxed.zoom, MAX_OVERLAY_ZOOM);
});

test("zoomByStep and panBy clamp to the image bounds and reset cleanly", () => {
  const start = resetViewTransform();
  const stepped = zoomByStep(media, container, start, 1);
  assert.ok(stepped.zoom > 1);
  const back = zoomByStep(media, container, stepped, -1);
  assert.equal(back.zoom, MIN_OVERLAY_ZOOM);
  assert.deepEqual(back, resetViewTransform());

  const zoomed = zoomAtPoint(media, container, start, { x: 600, y: 400 }, 2);
  const panned = panBy(media, container, zoomed, 10_000, 10_000);
  // Pan is clamped so the scaled image still covers the container (no empty gap).
  const base = baseFitLayout(media, container);
  const layout = viewLayout(base, panned);
  assert.ok(layout.offsetX <= 1e-9);
  assert.ok(layout.offsetY <= 1e-9);
  assert.ok(layout.offsetX + layout.displayWidth >= container.width - 1e-6);
  assert.ok(layout.offsetY + layout.displayHeight >= container.height - 1e-6);
});

test("pointer mapping under zoom/pan still yields normalized [0,1] coordinates", () => {
  const start = resetViewTransform();
  const zoomed = zoomAtPoint(media, container, start, { x: 300, y: 200 }, 1.5);
  const base = baseFitLayout(media, container);
  const layout = viewLayout(base, zoomed);
  const topLeft = viewportPointToNormalized(media, container, zoomed, {
    x: layout.offsetX,
    y: layout.offsetY,
  });
  assert.ok(Math.abs(topLeft.x) < 1e-9);
  assert.ok(Math.abs(topLeft.y) < 1e-9);
  const bottomRight = viewportPointToNormalized(media, container, zoomed, {
    x: layout.offsetX + layout.displayWidth,
    y: layout.offsetY + layout.displayHeight,
  });
  assert.ok(Math.abs(bottomRight.x - 1) < 1e-9);
  assert.ok(Math.abs(bottomRight.y - 1) < 1e-9);
});

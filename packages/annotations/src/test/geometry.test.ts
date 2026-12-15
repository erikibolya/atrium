import test from "node:test";
import assert from "node:assert/strict";
import {
  PIN_RADIUS_NORMALIZED,
  annotationBounds,
  boundsOfAnnotations,
  clamp01,
  clampAnnotation,
  clampPoint,
  computeFitLayout,
  distancePointToSegment,
  dragRect,
  hitTestAnnotation,
  hitTestAnnotations,
  naturalRectToNormalized,
  naturalToNormalized,
  nextPinNumber,
  normalizedRectToNatural,
  normalizedToNatural,
  normalizedToViewport,
  simplifyPolyline,
  strokeWidthPx,
  translateAnnotation,
  viewportToNormalized,
} from "../geometry.js";
import { annotationsAllShapes, arrowAnnotation, ellipseAnnotation, freehandAnnotation, pinAnnotation, rectangleAnnotation } from "./fixtures.js";

test("clamp helpers and dragRect produce sorted clamped normalized geometry", () => {
  assert.equal(clamp01(-2), 0);
  assert.equal(clamp01(2), 1);
  assert.equal(clamp01(Number.NaN), 0);
  assert.equal(clamp01(Number.POSITIVE_INFINITY), 1);
  assert.equal(clamp01(Number.NEGATIVE_INFINITY), 0);
  assert.deepEqual(clampPoint({ x: -1, y: 3 }), { x: 0, y: 1 });
  assert.deepEqual(dragRect({ x: 0.8, y: 0.9 }, { x: 0.2, y: 0.1 }), {
    x: 0.2,
    y: 0.1,
    width: 0.6000000000000001,
    height: 0.8,
  });
  assert.deepEqual(dragRect({ x: -1, y: -1 }, { x: 2, y: 2 }), { x: 0, y: 0, width: 1, height: 1 });
});

test("natural <-> normalized point and rectangle conversions", () => {
  const media = { width: 1440, height: 900 };
  assert.deepEqual(naturalToNormalized({ x: 720, y: 450 }, media), { x: 0.5, y: 0.5 });
  assert.deepEqual(normalizedToNatural({ x: 0.1, y: 0.2 }, media), { x: 144, y: 180 });
  assert.deepEqual(naturalToNormalized({ x: 2880, y: -90 }, media), { x: 1, y: 0 });
  assert.deepEqual(naturalToNormalized({ x: 2880, y: 900 }, media, { clamp: false }), {
    x: 2,
    y: 1,
  });

  const rect = naturalRectToNormalized({ x: 144, y: 180, width: 432, height: 225 }, media);
  assert.deepEqual(rect, { x: 0.1, y: 0.2, width: 0.3, height: 0.25 });
  assert.deepEqual(normalizedRectToNatural(rect, media), {
    x: 144,
    y: 180,
    width: 432,
    height: 225,
  });
  const overflowing = naturalRectToNormalized({ x: 1296, y: 810, width: 432, height: 225 }, media);
  assert.deepEqual(overflowing, { x: 0.9, y: 0.9, width: 0.09999999999999998, height: 0.09999999999999998 });
  assert.throws(() => naturalToNormalized({ x: 1, y: 1 }, { width: 0, height: 10 }), RangeError);
  assert.throws(() => normalizedRectToNatural({ x: 0, y: 0, width: 1, height: 1 }, { width: 1, height: -1 }), RangeError);
});

test("computeFitLayout handles contain letterboxing and cover cropping", () => {
  const media = { width: 100, height: 50 };
  const contain = computeFitLayout(media, { width: 200, height: 200 }, "contain");
  assert.deepEqual(contain, {
    mode: "contain",
    scale: 2,
    offsetX: 0,
    offsetY: 50,
    displayWidth: 200,
    displayHeight: 100,
  });
  const cover = computeFitLayout(media, { width: 200, height: 200 }, "cover");
  assert.deepEqual(cover, {
    mode: "cover",
    scale: 4,
    offsetX: -100,
    offsetY: 0,
    displayWidth: 400,
    displayHeight: 200,
  });

  assert.deepEqual(normalizedToViewport({ x: 0.25, y: 0.5 }, contain), { x: 50, y: 100 });
  assert.deepEqual(viewportToNormalized({ x: 100, y: 75 }, contain), { x: 0.5, y: 0.25 });
  assert.deepEqual(viewportToNormalized({ x: -50, y: 400 }, contain), { x: 0, y: 1 });
  assert.deepEqual(viewportToNormalized({ x: -50, y: 400 }, contain, { clamp: false }), {
    x: -0.25,
    y: 3.5,
  });
  assert.throws(() => computeFitLayout({ width: 0, height: 1 }, { width: 1, height: 1 }), RangeError);
  assert.throws(() => computeFitLayout(media, { width: 1, height: 0 }), RangeError);
  assert.equal(strokeWidthPx(0.003, { width: 1440, height: 900 }, { scale: 2 }), 0.003 * 900 * 2);
  assert.equal(strokeWidthPx(0.003, { width: 1440, height: 900 }), 2.7);
});

test("annotationBounds and boundsOfAnnotations cover every shape", () => {
  assert.deepEqual(annotationBounds(rectangleAnnotation()), { x: 0.1, y: 0.2, width: 0.3, height: 0.25 });
  assert.deepEqual(annotationBounds(ellipseAnnotation()), { x: 0.2, y: 0.3, width: 0.2, height: 0.1 });
  assert.deepEqual(
    annotationBounds(arrowAnnotation({ from: { x: 0.8, y: 0.7 }, to: { x: 0.1, y: 0.2 } })),
    { x: 0.1, y: 0.2, width: 0.8 - 0.1, height: 0.7 - 0.2 },
  );
  assert.deepEqual(annotationBounds(freehandAnnotation()), {
    x: 0.1,
    y: 0.1,
    width: 0.3 - 0.1,
    height: 0.15 - 0.1,
  });
  assert.equal(annotationBounds(freehandAnnotation({ points: [] })), null);
  assert.deepEqual(annotationBounds(pinAnnotation(1)), { x: 0.42, y: 0.33, width: 0, height: 0 });

  const union = boundsOfAnnotations(annotationsAllShapes());
  assert.ok(union);
  assert.ok(union.x <= 0.1);
  assert.ok(union.y <= 0.1);
  assert.ok(union.x + union.width >= 0.8);
  assert.ok(union.y + union.height >= 0.7);
  assert.equal(boundsOfAnnotations([]), null);
  assert.equal(boundsOfAnnotations([freehandAnnotation({ points: [] })]), null);
});

test("distancePointToSegment and hitTestAnnotation handle every shape", () => {
  assert.equal(distancePointToSegment({ x: 0.5, y: 0.5 }, { x: 0, y: 0 }, { x: 1, y: 0 }), 0.5);
  assert.equal(distancePointToSegment({ x: 0.5, y: 0.5 }, { x: 0.5, y: 0.5 }, { x: 0.5, y: 0.5 }), 0);

  const rect = rectangleAnnotation(); // x .1 y .2 w .3 h .25
  assert.equal(hitTestAnnotation(rect, { x: 0.2, y: 0.3 }, 0.01), true);
  assert.equal(hitTestAnnotation(rect, { x: 0.095, y: 0.3 }, 0.01), true);
  assert.equal(hitTestAnnotation(rect, { x: 0.08, y: 0.3 }, 0.01), false);

  const ellipse = ellipseAnnotation(); // x .2 y .3 w .2 h .1
  assert.equal(hitTestAnnotation(ellipse, { x: 0.3, y: 0.35 }, 0), true);
  assert.equal(hitTestAnnotation(ellipse, { x: 0.21, y: 0.31 }, 0), false);
  assert.equal(hitTestAnnotation(ellipse, { x: 0.2, y: 0.35 }, 0), true);

  const arrow = arrowAnnotation({ from: { x: 0, y: 0 }, to: { x: 1, y: 1 } });
  assert.equal(hitTestAnnotation(arrow, { x: 0.5, y: 0.505 }, 0.01), true);
  assert.equal(hitTestAnnotation(arrow, { x: 0.5, y: 0.6 }, 0.01), false);

  const pen = freehandAnnotation();
  assert.equal(hitTestAnnotation(pen, { x: 0.2, y: 0.15 }, 0.01), true);
  assert.equal(hitTestAnnotation(pen, { x: 0.2, y: 0.3 }, 0.01), false);
  const closedPen = freehandAnnotation({ closed: true, points: [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 1, y: 1 }] });
  assert.equal(hitTestAnnotation(closedPen, { x: 0.5, y: 0.5 }, 0.01), true);

  const pin = pinAnnotation(1, { x: 0.5, y: 0.5 });
  assert.equal(hitTestAnnotation(pin, { x: 0.5 + PIN_RADIUS_NORMALIZED * 0.5, y: 0.5 }, 0.001), true);
  assert.equal(hitTestAnnotation(pin, { x: 0.55, y: 0.5 }, 0.001), false);

  assert.throws(() => hitTestAnnotation(rect, { x: 0.2, y: 0.2 }, -1), RangeError);

  const first = rectangleAnnotation({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e40" });
  const second = rectangleAnnotation({ id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e41", x: 0.15 });
  assert.equal(hitTestAnnotations([first, second], { x: 0.2, y: 0.3 })?.id, second.id);
  assert.equal(hitTestAnnotations([first, second], { x: 0.11, y: 0.3 })?.id, first.id);
  assert.equal(hitTestAnnotations([first], { x: 0.9, y: 0.9 }), null);
});

test("translateAnnotation and clampAnnotation keep geometry inside [0,1]", () => {
  const rect = rectangleAnnotation(); // bounds .1,.2,.3,.25
  const moved = translateAnnotation(rect, 0.2, -0.1);
  assert.equal(moved.type, "rectangle");
  if (moved.type === "rectangle") {
    assert.equal(moved.x, 0.30000000000000004);
    assert.equal(moved.y, 0.1);
  }
  assert.equal(rect.x, 0.1); // immutable

  const clampedRight = translateAnnotation(rect, 5, 5);
  assert.equal(clampedRight.type, "rectangle");
  if (clampedRight.type === "rectangle") {
    assert.ok(Math.abs(clampedRight.x + clampedRight.width - 1) < 1e-12);
    assert.ok(Math.abs(clampedRight.y + clampedRight.height - 1) < 1e-12);
  }
  const clampedLeft = translateAnnotation(rect, -5, -5);
  if (clampedLeft.type === "rectangle") {
    assert.equal(clampedLeft.x, 0);
    assert.equal(clampedLeft.y, 0);
  }

  const arrow = translateAnnotation(arrowAnnotation(), 5, 0);
  if (arrow.type === "arrow") {
    assert.ok(arrow.from.x <= 1 && arrow.to.x <= 1);
    assert.ok(Math.abs(arrow.to.x - arrow.from.x - 0.7) < 1e-9);
  }
  const pen = translateAnnotation(freehandAnnotation(), 0, 5);
  if (pen.type === "freehand") {
    assert.ok(pen.points.every((p) => p.y <= 1 && p.y >= 0.9));
  }
  const pin = translateAnnotation(pinAnnotation(1), -5, -5);
  if (pin.type === "pin") {
    assert.deepEqual({ x: pin.x, y: pin.y }, { x: 0, y: 0 });
  }
  assert.throws(() => translateAnnotation(rect, Number.NaN, 0), RangeError);

  const overflow = rectangleAnnotation({ x: 0.9, width: 0.5, height: 0.5, y: 0.8 });
  const clamped = clampAnnotation(overflow);
  if (clamped.type === "rectangle") {
    assert.equal(clamped.x, 0.9);
    assert.equal(clamped.width, 0.09999999999999998);
    assert.equal(clamped.height, 0.19999999999999996);
  }
  const clampedArrow = clampAnnotation(arrowAnnotation({ from: { x: -1, y: 2 }, to: { x: 3, y: -2 } }));
  if (clampedArrow.type === "arrow") {
    assert.deepEqual(clampedArrow.from, { x: 0, y: 1 });
    assert.deepEqual(clampedArrow.to, { x: 1, y: 0 });
  }
  const clampedPin = clampAnnotation(pinAnnotation(1, { x: -0.5, y: 1.5 }));
  if (clampedPin.type === "pin") assert.deepEqual({ x: clampedPin.x, y: clampedPin.y }, { x: 0, y: 1 });
});

test("nextPinNumber assigns stable sequential numbers", () => {
  assert.equal(nextPinNumber([]), 1);
  assert.equal(nextPinNumber([rectangleAnnotation()]), 1);
  assert.equal(nextPinNumber([pinAnnotation(1), pinAnnotation(3)]), 4);
  assert.equal(nextPinNumber([pinAnnotation(2), rectangleAnnotation(), pinAnnotation(5)]), 6);
});

test("simplifyPolyline preserves endpoints and drops points within tolerance", () => {
  const line = [
    { x: 0, y: 0 },
    { x: 0.25, y: 0.001 },
    { x: 0.5, y: 0 },
    { x: 0.75, y: -0.001 },
    { x: 1, y: 0 },
  ];
  assert.deepEqual(simplifyPolyline(line, 0.01), [
    { x: 0, y: 0 },
    { x: 1, y: 0 },
  ]);
  assert.equal(simplifyPolyline([{ x: 0, y: 0 }, { x: 1, y: 1 }], 0.1).length, 2);
  const zigzag = [
    { x: 0, y: 0 },
    { x: 0.5, y: 0.5 },
    { x: 1, y: 0 },
  ];
  assert.equal(simplifyPolyline(zigzag, 0.1).length, 3);
  assert.equal(simplifyPolyline(zigzag, 0.6).length, 2);
  assert.equal(simplifyPolyline([], 0.1).length, 0);
  assert.throws(() => simplifyPolyline(line, -1), RangeError);
});

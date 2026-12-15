import test from "node:test";
import assert from "node:assert/strict";
import {
  ARROW_HEAD_FRACTION,
  PIN_RADIUS_FRACTION,
  buildRenderPlan,
  renderBoundsPx,
} from "../render-plan.js";
import { annotationsAllShapes, pinAnnotation, rectangleAnnotation } from "./fixtures.js";

test("buildRenderPlan converts normalized shapes into natural-pixel draw ops", () => {
  const annotations = annotationsAllShapes();
  const snapshot = structuredClone(annotations);
  const plan = buildRenderPlan({ width: 1000, height: 500, annotations });
  assert.equal(plan.width, 1000);
  assert.equal(plan.height, 500);
  assert.equal(plan.ops.length, 5);
  assert.deepEqual(annotations, snapshot);
  assert.equal(PIN_RADIUS_FRACTION, 0.012);
  assert.equal(ARROW_HEAD_FRACTION, 0.016);

  const [rect, ellipse, arrow, freehand, pin] = plan.ops as [
    (typeof plan.ops)[number],
    (typeof plan.ops)[number],
    (typeof plan.ops)[number],
    (typeof plan.ops)[number],
    (typeof plan.ops)[number],
  ];
  assert.deepEqual(rect, {
    kind: "rectangle",
    id: annotations[0]!.id,
    x: 100,
    y: 100,
    width: 300,
    height: 125,
    color: "#f43f5e",
    opacity: 1,
    strokeWidth: 1.5,
  });
  assert.equal(ellipse.kind, "ellipse");
  if (ellipse.kind === "ellipse") {
    assert.equal(ellipse.id, annotations[1]!.id);
    assert.ok(Math.abs(ellipse.cx - 300) < 1e-9);
    assert.equal(ellipse.cy, 175);
    assert.equal(ellipse.rx, 100);
    assert.equal(ellipse.ry, 25);
    assert.equal(ellipse.color, "#14b8a6");
    assert.equal(ellipse.opacity, 1);
    assert.equal(ellipse.strokeWidth, 1.5);
  }
  assert.deepEqual(arrow, {
    kind: "arrow",
    id: annotations[2]!.id,
    from: { x: 100, y: 50 },
    to: { x: 800, y: 350 },
    headSize: 8,
    color: "#3b82f6",
    opacity: 1,
    strokeWidth: 1.5,
  });
  assert.deepEqual(freehand, {
    kind: "freehand",
    id: annotations[3]!.id,
    points: [
      { x: 100, y: 50 },
      { x: 200, y: 75 },
      { x: 300, y: 50 },
    ],
    closed: false,
    color: "#facc15",
    opacity: 1,
    strokeWidth: 1.5,
  });
  assert.deepEqual(pin, {
    kind: "pin",
    id: annotations[4]!.id,
    x: 420,
    y: 165,
    radius: 6,
    number: 1,
    color: "#f43f5e",
    opacity: 1,
  });
});

test("buildRenderPlan supports fraction overrides, filters and rejects bad dimensions", () => {
  const annotations = [
    rectangleAnnotation({ style: { color: "#f43f5e", stroke_width: 0.01, opacity: 0.5 } }),
    pinAnnotation(2),
  ];
  const plan = buildRenderPlan({
    width: 200,
    height: 100,
    annotations,
    pinRadiusFraction: 0.05,
    arrowHeadFraction: 0.1,
    includeAnnotation: (a) => a.type === "pin",
  });
  assert.equal(plan.ops.length, 1);
  const pin = plan.ops[0]!;
  assert.equal(pin.kind, "pin");
  if (pin.kind === "pin") {
    assert.equal(pin.radius, 5);
    assert.equal(pin.number, 2);
    assert.equal(pin.opacity, 1);
  }
  const full = buildRenderPlan({ width: 200, height: 100, annotations, arrowHeadFraction: 0.1 });
  const rectOp = full.ops[0]!;
  if (rectOp.kind === "rectangle") {
    assert.equal(rectOp.strokeWidth, 1);
    assert.equal(rectOp.opacity, 0.5);
  }
  assert.throws(() => buildRenderPlan({ width: 0, height: 100, annotations }), RangeError);
  assert.throws(() => buildRenderPlan({ width: 100, height: Number.NaN, annotations }), RangeError);
  assert.throws(() => buildRenderPlan({ width: 100, height: 100, annotations, pinRadiusFraction: -1 }), RangeError);
});

test("renderBoundsPx returns padded clamped pixel bounds", () => {
  const annotations = [
    rectangleAnnotation({ x: 0.1, y: 0.2, width: 0.3, height: 0.25 }),
    pinAnnotation(1, { x: 0.8, y: 0.7 }),
  ];
  assert.deepEqual(renderBoundsPx(annotations, 1000, 500, 10), {
    x: 90,
    y: 90,
    width: 720,
    height: 270,
  });
  assert.deepEqual(renderBoundsPx(annotations, 1000, 500, 1000), {
    x: 0,
    y: 0,
    width: 1000,
    height: 500,
  });
  assert.equal(renderBoundsPx([], 1000, 500), null);
  assert.throws(() => renderBoundsPx(annotations, 1000, 0), RangeError);
  assert.throws(() => renderBoundsPx(annotations, 1000, 500, -1), RangeError);
});

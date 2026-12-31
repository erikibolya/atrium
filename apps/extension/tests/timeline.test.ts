import test from "node:test";
import assert from "node:assert/strict";
import { formatTimecode } from "@atrium/annotations";
import { t } from "../src/lib/i18n.ts";
import {
  createVideoMarkerAnnotation,
  createVideoRangeAnnotation,
  markerLabel,
  panTimeline,
  percentOfWindow,
  playbackAdvance,
  resetTimelineView,
  stepFrameTime,
  timelineKeyStep,
  timelineMarkerLayouts,
  timelineWindow,
  validateRangeInputs,
  windowPercentToMs,
  zoomTimelineAt,
} from "../src/overlay/timeline.ts";

const COLOR = "#f43f5e";

test("unknown cadence uses 33 ms steps without promising frame accuracy", () => {
  assert.equal(stepFrameTime(100, 1, undefined, 1000), 133);
  assert.equal(timelineKeyStep(500, "ArrowLeft", undefined, 1000, true), 170);
  assert.equal(stepFrameTime(100, 1, 25, 1000), 140);
  for (const lang of ["en", "cs"] as const) {
    for (const key of ["record.prevFrame", "record.nextFrame"] as const) {
      assert.doesNotMatch(t(key, undefined, lang), /frame|snímek/i);
    }
  }
});

test("timeline window/zoom/pan keep playhead anchored and clamp to duration", () => {
  const base = timelineWindow(10_000, resetTimelineView());
  assert.deepEqual(base, { durationMs: 10_000, zoom: 1, startMs: 0, endMs: 10_000, spanMs: 10_000 });
  const zoomed = zoomTimelineAt(resetTimelineView(), 2, 5_000, 10_000);
  assert.equal(zoomed.zoom, 2);
  const win = timelineWindow(10_000, zoomed);
  assert.equal(win.spanMs, 5_000);
  assert.equal(percentOfWindow(5_000, win), 50);
  assert.equal(windowPercentToMs(50, win), 5_000);
  assert.equal(windowPercentToMs(-5, win), win.startMs);
  assert.equal(windowPercentToMs(150, win), win.endMs);
  const panned = panTimeline({ zoom: 2, panMs: 0 }, 2_000, 10_000);
  assert.equal(panned.panMs, 2_000);
  const clamped = panTimeline({ zoom: 2, panMs: 0 }, 99_000, 10_000);
  assert.equal(clamped.panMs, 5_000);
  const reset = zoomTimelineAt({ zoom: 8, panMs: 4_000 }, 0.01, 3_000, 10_000);
  assert.equal(reset.zoom, 1);
  assert.equal(reset.panMs, 0);
});

test("frame stepping, playback advance and keyboard stepping stay integer-bounded", () => {
  assert.equal(stepFrameTime(0, 1, 30, 1_000), 33);
  assert.equal(stepFrameTime(33, -1, 30, 1_000), 0);
  assert.equal(stepFrameTime(990, 1, 30, 1_000), 1_000);
  assert.equal(stepFrameTime(500, 1, 30, 1_000, 10), 830);
  assert.equal(playbackAdvance(950, 200, 1_000), 1_000);
  assert.equal(playbackAdvance(250, 100.6, 1_000), 351);
  assert.equal(timelineKeyStep(100, "ArrowRight", 30, 5_000), 133);
  assert.equal(timelineKeyStep(100, "ArrowLeft", 30, 5_000, true), 0);
  assert.equal(timelineKeyStep(100, "Home", 30, 5_000), 0);
  assert.equal(timelineKeyStep(100, "End", 30, 5_000), 5_000);
  assert.equal(timelineKeyStep(100, "x", 30, 5_000), 100);
  assert.equal(formatTimecode(1_234), "00:01.234");
});

test("video marker and range annotations validate integer timecodes within duration", () => {
  const marker = createVideoMarkerAnnotation({ annotations: [] }, 1_500, 5_000, { color: COLOR, note: "marker note" });
  assert.equal(marker.type, "pin");
  assert.deepEqual(marker.time, { at_ms: 1_500 });
  assert.equal(marker.note, "marker note");
  const marker2 = createVideoMarkerAnnotation({ annotations: [marker] }, 2_500, 5_000, { color: COLOR });
  assert.equal(marker2.type, "pin");
  if (marker2.type === "pin") assert.equal(marker2.number, 2);
  const clampedMarker = createVideoMarkerAnnotation({ annotations: [] }, 9_999, 5_000, { color: COLOR });
  assert.deepEqual(clampedMarker.time, { at_ms: 5_000 });

  const range = createVideoRangeAnnotation({ annotations: [] }, 5_000, {
    color: COLOR,
    startMs: 1_000,
    endMs: 3_000,
    note: "range note",
  });
  assert.equal(range.type, "rectangle");
  assert.deepEqual(range.time, { start_ms: 1_000, end_ms: 3_000 });
  assert.equal(markerLabel(range), "00:01.000–00:03.000");
  assert.equal(markerLabel(marker), "00:01.500");

  // Invalid color/out-of-range is rejected by the shared schema validator.
  assert.throws(() =>
    createVideoMarkerAnnotation({ annotations: [] }, 1_000, 5_000, { color: "red" }),
  );
  assert.throws(() =>
    createVideoRangeAnnotation({ annotations: [] }, 5_000, { color: COLOR, startMs: -1, endMs: 1_000 }),
  );
  assert.throws(() =>
    createVideoRangeAnnotation({ annotations: [] }, 5_000, { color: COLOR, startMs: 4_000, endMs: 9_000 }),
  );
  assert.throws(() =>
    createVideoRangeAnnotation({ annotations: [] }, 5_000, { color: COLOR, startMs: 2_000, endMs: 2_000 }),
  );
  assert.deepEqual(validateRangeInputs(0, 1_000, 5_000), { ok: true, start_ms: 0, end_ms: 1_000 });
  assert.equal(validateRangeInputs(1_000, 1_000, 5_000).ok, false);
  assert.equal(validateRangeInputs(0, 5_001, 5_000).ok, false);
  assert.equal(validateRangeInputs(0.5, 1_000, 5_000).ok, false);
});

test("timeline marker layouts map markers/ranges to track percentages with zoom/pan visibility", () => {
  const marker = createVideoMarkerAnnotation({ annotations: [] }, 5_000, 10_000, { color: COLOR });
  const range = createVideoRangeAnnotation({ annotations: [] }, 10_000, {
    color: COLOR,
    startMs: 2_000,
    endMs: 4_000,
  });
  const full = timelineMarkerLayouts([marker, range], 10_000, resetTimelineView());
  assert.equal(full.length, 2);
  const markerLayout = full.find((layout) => layout.id === marker.id)!;
  assert.equal(markerLayout.kind, "marker");
  assert.equal(markerLayout.leftPercent, 50);
  assert.equal(markerLayout.widthPercent, 0);
  assert.equal(markerLayout.visible, true);
  const rangeLayout = full.find((layout) => layout.id === range.id)!;
  assert.equal(rangeLayout.kind, "range");
  assert.equal(rangeLayout.leftPercent, 20);
  assert.equal(rangeLayout.widthPercent, 20);
  assert.equal(rangeLayout.visible, true);

  const zoomed = timelineMarkerLayouts([marker, range], 10_000, { zoom: 5, panMs: 5_000 });
  const zoomedMarker = zoomed.find((layout) => layout.id === marker.id)!;
  assert.equal(zoomedMarker.visible, true);
  const outsideRange = zoomed.find((layout) => layout.id === range.id)!;
  assert.equal(outsideRange.visible, false);
});

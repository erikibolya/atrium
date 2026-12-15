import test from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_MARKER_TOLERANCE_MS,
  annotationTimeSpan,
  annotationVisibleAt,
  clampTimecode,
  formatTimecode,
  isIntegerMs,
  isMarkerTime,
  makeMarkerTime,
  makeRangeTime,
  msToSeconds,
  parseTimecode,
  secondsToMs,
} from "../timecode.js";
import { rectangleAnnotation } from "./fixtures.js";

test("secondsToMs and msToSeconds convert with integer millisecond rounding", () => {
  assert.equal(secondsToMs(12.3456), 12346);
  assert.equal(secondsToMs(0), 0);
  assert.equal(secondsToMs(20), 20000);
  assert.equal(msToSeconds(12345), 12.345);
  assert.throws(() => secondsToMs(-0.1), RangeError);
  assert.throws(() => secondsToMs(Number.NaN), RangeError);
  assert.throws(() => msToSeconds(1.5), RangeError);
  assert.throws(() => msToSeconds(-1), RangeError);
});

test("isIntegerMs and clampTimecode handle finite timeline values", () => {
  assert.equal(isIntegerMs(12000), true);
  assert.equal(isIntegerMs(-5), true);
  assert.equal(isIntegerMs(1.25), false);
  assert.equal(isIntegerMs(Number.POSITIVE_INFINITY), false);
  assert.equal(isIntegerMs("12000"), false);
  assert.equal(clampTimecode(12345.6, 20000), 12346);
  assert.equal(clampTimecode(-10, 20000), 0);
  assert.equal(clampTimecode(25000, 20000), 20000);
  assert.throws(() => clampTimecode(Number.NaN, 1000), RangeError);
});

test("formatTimecode and parseTimecode round-trip marker and range formats", () => {
  assert.equal(formatTimecode(0), "00:00.000");
  assert.equal(formatTimecode(12345), "00:12.345");
  assert.equal(formatTimecode(75_001), "01:15.001");
  assert.equal(formatTimecode(3_661_001), "01:01:01.001");
  for (const ms of [0, 1, 999, 12_345, 75_001, 3_661_001]) {
    assert.equal(parseTimecode(formatTimecode(ms)), ms);
  }
  assert.equal(parseTimecode("00:12.5"), 12500);
  assert.equal(parseTimecode("00:12"), 12000);
  assert.equal(parseTimecode("75:00.000"), 4_500_000);
  assert.throws(() => parseTimecode("12"), /Invalid timecode/);
  assert.throws(() => parseTimecode("00:60.000"), /seconds/);
  assert.throws(() => parseTimecode("01:60:00"), /minutes/);
  assert.throws(() => formatTimecode(-1), RangeError);
  assert.throws(() => formatTimecode(1.5), RangeError);
});

test("makeMarkerTime and makeRangeTime enforce integer millisecond bounds", () => {
  assert.deepEqual(makeMarkerTime(12000, 20000), { at_ms: 12000 });
  assert.deepEqual(makeMarkerTime(0), { at_ms: 0 });
  assert.throws(() => makeMarkerTime(20001, 20000), RangeError);
  assert.throws(() => makeMarkerTime(-1), RangeError);
  assert.throws(() => makeMarkerTime(1.5), RangeError);

  assert.deepEqual(makeRangeTime(12000, 15500, 20000), { start_ms: 12000, end_ms: 15500 });
  assert.throws(() => makeRangeTime(100, 100), RangeError);
  assert.throws(() => makeRangeTime(200, 100), RangeError);
  assert.throws(() => makeRangeTime(0, 20001, 20000), RangeError);
  assert.throws(() => makeRangeTime(0.5, 10), RangeError);

  assert.equal(isMarkerTime(makeMarkerTime(5)), true);
  assert.equal(isMarkerTime(makeRangeTime(0, 10)), false);
});

test("annotationTimeSpan and annotationVisibleAt apply marker/range semantics", () => {
  const noTime = rectangleAnnotation();
  assert.equal(annotationTimeSpan(noTime), null);
  assert.equal(annotationVisibleAt(noTime, 999), true);

  const marker = { time: makeMarkerTime(12000) };
  assert.deepEqual(annotationTimeSpan(marker), { startMs: 12000, endMs: 12000 });
  assert.equal(annotationVisibleAt(marker, 12000), true);
  assert.equal(annotationVisibleAt(marker, 12000 + DEFAULT_MARKER_TOLERANCE_MS), true);
  assert.equal(annotationVisibleAt(marker, 12001 + DEFAULT_MARKER_TOLERANCE_MS), false);
  assert.equal(annotationVisibleAt(marker, 0, 12000), true);

  const range = { time: makeRangeTime(12000, 15500) };
  assert.deepEqual(annotationTimeSpan(range), { startMs: 12000, endMs: 15500 });
  assert.equal(annotationVisibleAt(range, 11999), false);
  assert.equal(annotationVisibleAt(range, 12000), true);
  assert.equal(annotationVisibleAt(range, 15500), true);
  assert.equal(annotationVisibleAt(range, 15501), false);
  assert.throws(() => annotationVisibleAt(range, Number.NaN), RangeError);
});

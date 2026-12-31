import test from "node:test";
import assert from "node:assert/strict";
import {
  annotationTimeLabel,
  formatRecordingDuration,
  recordingBadgeModel,
  recordingMetaLabel,
  recordingStatusModel,
  timelineRenderModel,
  tracePreviewLines,
} from "../src/sidepanel/record-model.ts";
import {
  idleRecordingStatus,
  type RecordingDraft,
  type RecordingStatus,
  type TraceDraft,
} from "../src/lib/recording-drafts.ts";
import { resetTimelineView } from "../src/overlay/timeline.ts";
import { BASE_TIME, IDS, validViewport } from "./helpers.ts";

const video: RecordingDraft = {
  schema_version: 1,
  draft_id: IDS.draft,
  created_at: BASE_TIME,
  updated_at: BASE_TIME,
  kind: "video",
  source: "extension",
  project_id: null,
  task_id: null,
  url: "https://example.test/checkout",
  page_title: "Checkout",
  viewport: validViewport(),
  media: { mime: "video/webm", size_bytes: 100, width: 1280, height: 720, duration_ms: 2_000, fps: 30, frame_count: 60 },
  annotations: [
    {
      id: IDS.user,
      type: "pin",
      x: 0.5,
      y: 0.5,
      number: 1,
      style: { color: "#f43f5e", stroke_width: 0.003, opacity: 1 },
      time: { at_ms: 1_000 },
      note: "marker note",
    },
  ],
  summary: "",
  upload_state: "local",
};

const trace: TraceDraft = {
  schema_version: 1,
  draft_id: IDS.draft2,
  created_at: BASE_TIME,
  updated_at: BASE_TIME,
  kind: "trace",
  source: "extension",
  project_id: null,
  task_id: null,
  url: "https://example.test/checkout",
  page_title: "Checkout",
  viewport: validViewport(),
  media: { width: 1440, height: 900 },
  annotations: [],
  summary: "",
  upload_state: "local",
  trace: {
    version: 1,
    console: [{ level: "error", timestamp_ms: 5, message: "boom" }],
    network: [{ method: "GET", url: "https://example.test/api?page=1", status: 200 }],
    actions: [{ kind: "key", timestamp_ms: 7 }],
  },
};

test("recording status model localizes states, indicator/banner visibility and control gating", () => {
  const idle = recordingStatusModel(idleRecordingStatus(), "en");
  assert.equal(idle.label, "Idle");
  assert.equal(idle.className, "pill pill--neutral");
  assert.equal(idle.indicatorVisible, false);
  assert.equal(idle.canStart, true);
  assert.equal(idle.canStop, false);
  assert.equal(idle.canTraceStart, true);

  const recording: RecordingStatus = {
    ...idleRecordingStatus(),
    state: "recording",
    kind: "video",
    recording_id: IDS.draft,
    elapsed_ms: 12_345,
    debugger_active: true,
    warnings: ["duration_warning:near cap"],
  };
  const active = recordingStatusModel(recording, "en");
  assert.equal(active.label, "Recording");
  assert.equal(active.className, "pill pill--warn");
  assert.equal(active.indicatorVisible, true);
  assert.match(active.indicatorText, /Recording tab/);
  assert.equal(active.debuggerBannerVisible, true);
  assert.equal(active.canStart, false);
  assert.equal(active.canStop, true);
  assert.equal(active.canCancel, true);
  assert.equal(active.canTraceStart, false);
  assert.deepEqual(active.warnings, ["Recording will stop soon."]);
  assert.deepEqual(recordingStatusModel(recording, "cs").warnings, ["Nahrávání se brzy zastaví."]);
  const capped = { ...recording, state: "ready" as const, warnings: [
    ...recording.warnings, "cap_reached:Duration cap reached; stopping recording.",
  ] };
  assert.deepEqual(recordingStatusModel(capped, "en").warnings, ["Recording stopped at the time limit."]);
  assert.deepEqual(recordingStatusModel(capped, "cs").warnings, ["Nahrávání skončilo po dosažení časového limitu."]);

  const traceActive = recordingStatusModel({ ...recording, kind: "trace", debugger_active: true }, "en");
  assert.match(traceActive.indicatorText, /Trace capture active/);
  assert.equal(traceActive.traceActive, true);

  const ready = recordingStatusModel({ ...idleRecordingStatus(), state: "ready", kind: "video", draft_id: IDS.draft }, "cs");
  assert.equal(ready.label, "Připraveno");
  assert.equal(ready.className, "pill pill--ok");
  assert.equal(ready.canStart, true);
  assert.equal(ready.canStop, false);

  const error = recordingStatusModel(
    { ...idleRecordingStatus(), state: "error", error: { code: "recording_too_large", message: "too big" } },
    "en",
  );
  assert.equal(error.className, "pill pill--error");
  assert.match(error.detail, /size cap/);
});

test("the two recording clocks and unmeasurable playback are explained in both languages", () => {
  const status: RecordingStatus = {
    ...idleRecordingStatus(), state: "ready", kind: "video", elapsed_ms: 119_900,
    warnings: ["recording_timeline_difference:118355"],
  };
  assert.match(recordingStatusModel(status, "en").warnings[0]!, /01:59\.900.*01:58\.355/);
  assert.match(recordingStatusModel(status, "cs").warnings[0]!, /Nahrávání.*01:59\.900.*01:58\.355/);
  status.warnings = ["recording_timeline_estimated"];
  assert.match(recordingStatusModel(status, "en").warnings[0]!, /estimate/);
  assert.match(recordingStatusModel(status, "cs").warnings[0]!, /odhad/);
  const estimated = { ...video, capture_elapsed_ms: 2_000, timeline_estimated: true as const };
  assert.match(recordingMetaLabel(estimated, "en"), /00:02\.000 \(estimated\)/);
  assert.match(recordingMetaLabel(estimated, "cs"), /00:02\.000 \(odhad\)/);
});

test("recording badges/meta/time labels/trace preview/timeline render model are deterministic", () => {
  assert.equal(formatRecordingDuration(2_500), "00:02.500");
  const local = recordingBadgeModel(video, null, "en");
  assert.equal(local.label, "Local");
  assert.equal(local.className, "pill pill--neutral");
  const queued = recordingBadgeModel(
    video,
    {
      draft_id: IDS.draft,
      idempotency_key: "k",
      status: "retry_wait",
      attempts: 1,
      next_retry_at: 100,
      project_id: IDS.project,
      server_origin: "https://atrium.test",
      account_id: null,
      created_at: BASE_TIME,
      updated_at: BASE_TIME,
      last_error: "offline",
    },
    "en",
  );
  assert.equal(queued.label, "Retry queued");
  assert.equal(queued.className, "pill pill--warn");
  assert.equal(queued.detail, "offline");
  assert.equal(recordingMetaLabel(video, "en"), "1280×720 px · 00:02.000 · 1 annotation(s)");
  assert.equal(recordingMetaLabel(trace, "en"), "1 console · 1 network · 1 actions");
  assert.equal(annotationTimeLabel(video.annotations[0]!, "en"), "Marker 00:01.000");
  assert.equal(
    annotationTimeLabel(
      { ...video.annotations[0]!, time: { start_ms: 1_000, end_ms: 1_500 } },
      "en",
    ),
    "Range 00:01.000–00:01.500",
  );
  assert.deepEqual(tracePreviewLines(trace), ["GET https://example.test/api?page=1 (200)", "[error] boom · 5 ms", "key · 7 ms"]);
  const timeline = timelineRenderModel(video, resetTimelineView());
  assert.equal(timeline.markers.length, 1);
  assert.match(timeline.markers[0]!.className, /timeline-marker--marker/);
  assert.equal(timeline.markers[0]!.leftPercent, 50);
  assert.equal(timeline.markers[0]!.visible, true);
  assert.match(timeline.markers[0]!.title, /marker note/);
  assert.equal(timeline.window.durationMs, 2_000);
});

test("trace pages cover all sections, timings and escaped text on an attached trace", () => {
  const draft: RecordingDraft = { ...video, trace: {
    version: 1,
    network: [{ method: "POST", url: "https://example.test", status: 201, duration_ms: 0 }],
    console: [{ level: "info", timestamp_ms: 6, message: "one\n[error] two\u202e" }],
    actions: [{ kind: "key", timestamp_ms: 7 }, { kind: "click", timestamp_ms: 42, target: "#review" }],
  } };
  assert.deepEqual(tracePreviewLines(draft, 2), [
    "POST https://example.test (201) · 0 ms", "[info] one\\u000a[error] two\\u202e · 6 ms",
  ]);
  assert.deepEqual(tracePreviewLines(draft, 2, 1), ["[info] one\\u000a[error] two\\u202e · 6 ms", "key · 7 ms"]);
  assert.deepEqual(tracePreviewLines(draft, 2, 2), ["key · 7 ms", "click #review · 42 ms"]);
  assert.deepEqual(tracePreviewLines(draft, 2, 3), ["click #review · 42 ms"]);
  assert.deepEqual(tracePreviewLines(draft, 2, 4), []);
  assert.deepEqual(tracePreviewLines(video), []);
  assert.equal(draft.trace!.console[0]!.message, "one\n[error] two\u202e");
});

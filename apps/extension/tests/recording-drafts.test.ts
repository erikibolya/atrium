import test from "node:test";
import assert from "node:assert/strict";
import { CaptureValidationError, newUuidV7, type Annotation } from "@atrium/annotations";
import {
  MemoryRecordingMediaStore,
  RECORDINGS_STORAGE_KEY,
  RECORDING_STATE_STORAGE_KEY,
  MAX_RECORDING_DRAFTS,
  MAX_TRACE_DRAFTS,
  clearRecordingStore,
  emptyRecordingStore,
  loadRecordingItem,
  loadRecordingStatus,
  loadRecordingStore,
  normalizeRecordingStatus,
  normalizeRecordingSession,
  normalizeRecordingStore,
  recordingItemBlob,
  recordingItemToUploadMetadata,
  redactRecordingDraftForUpload,
  redactTraceDraftForUpload,
  removeRecordingItem,
  replaceRecordingAnnotations,
  saveRecordingItem,
  setActiveRecordingItem,
  setRecordingSummary,
  updateRecordingAnnotationNote,
  upsertRecordingItem,
  validateRecordingDraft,
  validateTraceDraft,
  dataUrlToBlob,
  blobToDataUrl,
  attachExportMedia,
  type RecordingDraft,
  type TraceDraft,
} from "../src/lib/recording-drafts.ts";
import {
  TraceScrubError,
  scrubTraceDocument,
  traceDocumentToJson,
} from "../src/background/recording-trace.ts";
import {
  buildOfflineBundle,
  importOfflineBundle,
  parseOfflineBundle,
  serializeOfflineBundle,
  exportOfflineBundle,
} from "../src/lib/offline.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { BASE_TIME, IDS, OTHER_PAT, VALID_PAT, validViewport, makeDraft } from "./helpers.ts";
import { createVideoMarkerAnnotation, createVideoRangeAnnotation } from "../src/overlay/timeline.ts";

const COLOR = "#f43f5e";
const TOKEN = `atr_pat_${"R".repeat(43)}`;
const JWT = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";

function videoDraft(overrides: Partial<RecordingDraft> = {}): RecordingDraft {
  const base: RecordingDraft = {
    schema_version: 1,
    draft_id: IDS.draft,
    created_at: BASE_TIME,
    updated_at: BASE_TIME,
    kind: "video",
    source: "extension",
    project_id: null,
    task_id: null,
    url: "https://example.test/checkout?token=querysecret",
    page_title: `Checkout ${TOKEN}`,
    viewport: validViewport(),
    media: {
      mime: "video/webm",
      size_bytes: 11,
      width: 1280,
      height: 720,
      duration_ms: 4_000,
      fps: 30,
      frame_count: 120,
    },
    annotations: [],
    summary: `Summary ${JWT} password=hunter2`,
    upload_state: "local",
    ...overrides,
  };
  return base;
}

function traceDraft(overrides: Partial<TraceDraft> = {}): TraceDraft {
  const trace = scrubTraceDocument({
    version: 1,
    console: [{ level: "error", timestamp_ms: 10, message: `failed ${TOKEN} ${JWT}` }],
    network: [
      {
        method: "GET",
        url: `https://example.test/api?token=${OTHER_PAT}&page=1#frag`,
        status: 500,
        headers: { Cookie: "session=cookie-secret" },
      },
    ],
    actions: [
      { kind: "click", timestamp_ms: 5, target: `button#pay ${TOKEN}` },
      { kind: "key", timestamp_ms: 7, target: "input#card", text: "4242" },
    ],
  }).document;
  return {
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
    trace,
    ...overrides,
  };
}

test("recorded blob references reject an invalid revision or a replacement during the read", async () => {
  const store = new MemoryRecordingMediaStore();
  const draft = videoDraft();
  await store.put(draft.draft_id, new Blob(["hello world"], { type: draft.media.mime }));
  draft.media_revision = (await store.revision(draft.draft_id))!;
  assert.equal(await (await recordingItemBlob(draft, store))?.text(), "hello world");
  const read = store.get.bind(store);
  store.get = async id => {
    const previous = await read(id);
    await store.put(id, new Blob(["other bytes"], { type: draft.media.mime }));
    return previous;
  };
  assert.equal(await recordingItemBlob(draft, store), null);
  for (const media_revision of ["", "legacy", null, 2]) {
    assert.throws(() => validateRecordingDraft({ ...draft, media_revision }), CaptureValidationError);
  }
  const bundle = buildOfflineBundle([], { recordings: [draft] });
  assert.doesNotMatch(serializeOfflineBundle(bundle), /media_revision/);
  const forged = { ...bundle, recordings: [{ ...draft, media_revision: IDS.task }] };
  await assert.rejects(importOfflineBundle(JSON.stringify(forged), createMemoryStorage()));
});

test("unknown frame statistics stay absent across upload, export and import", async () => {
  const media = { mime: "video/webm" as const, size_bytes: 3, width: 640, height: 480, duration_ms: 1000 };
  const draft = videoDraft({ media, media_data_url: "data:video/webm;base64,YWJj" });
  assert.deepEqual(recordingItemToUploadMetadata(draft).media, { width: 640, height: 480, duration_ms: 1000 });
  const bundle = buildOfflineBundle([], { now: BASE_TIME, recordings: [draft] });
  const json = serializeOfflineBundle(bundle);
  assert.doesNotMatch(json, /undefined|fps|frame_count|frames=/);
  const storage = createMemoryStorage();
  await importOfflineBundle(json, storage);
  assert.deepEqual((await loadRecordingStore(storage)).recordings[0]!.media, media);
});

test("offline review retains elapsed time and identifies estimates while the wire format stays stable", async () => {
  const media = { mime: "video/webm" as const, size_bytes: 3, width: 640, height: 480, duration_ms: 1000 };
  const draft = videoDraft({ media, media_data_url: "data:video/webm;base64,YWJj" });
  for (const timing of [{ capture_elapsed_ms: 2_500 }, { capture_elapsed_ms: 1_000, timeline_estimated: true }] as const) {
    const saved = { ...draft, ...timing };
    const bundle = buildOfflineBundle([], { now: BASE_TIME, recordings: [saved] });
    const json = serializeOfflineBundle(bundle);
    const storage = createMemoryStorage();
    await importOfflineBundle(json, storage);
    const restored = (await loadRecordingStore(storage)).recordings[0]!;
    assert.equal(restored.capture_elapsed_ms, timing.capture_elapsed_ms);
    assert.equal(restored.timeline_estimated, saved.timeline_estimated);
    assert.deepEqual(recordingItemToUploadMetadata(restored), recordingItemToUploadMetadata(draft));
    assert.match(bundle.files["review.md"], new RegExp(`recording time: ${timing.capture_elapsed_ms} ms`));
    assert.match(bundle.files["AI-PROMPT.md"], new RegExp(`capture_elapsed_ms=${timing.capture_elapsed_ms}`));
    assert.equal(bundle.files["review.md"].includes("(estimated)"), !!saved.timeline_estimated);
    assert.equal(bundle.files["AI-PROMPT.md"].includes("timeline_estimated=true"), !!saved.timeline_estimated);
  }
  for (const timing of [
    { capture_elapsed_ms: 0 }, { capture_elapsed_ms: 3_600_001 }, { capture_elapsed_ms: 1.5 },
    { timeline_estimated: true }, { timeline_estimated: "yes", capture_elapsed_ms: 1000 },
    { timeline_estimated: true, capture_elapsed_ms: 1001 },
  ]) assert.throws(() => validateRecordingDraft({ ...draft, ...timing }), CaptureValidationError);
});

test("a gap must be a measured interval within the video and survives an offline bundle", async () => {
  const frame_gap = { start_ms: 1_000, end_ms: 3_200 };
  const draft = videoDraft({ capture_elapsed_ms: 4_000, frame_gap });
  for (const invalid of [
    { frame_gap: { ...frame_gap, end_ms: 4_001 } }, { frame_gap: { ...frame_gap, start_ms: -1 } },
    { frame_gap: { ...frame_gap, start_ms: 1.5 } }, { frame_gap: { start_ms: 0, end_ms: 999 } },
    { frame_gap: { ...frame_gap, note: "extra" } }, { timeline_estimated: true }, { frame_gap: [] },
    { frame_gap: null }, { media: { ...draft.media, mime: "video/mp4" } },
  ]) assert.throws(() => validateRecordingDraft({ ...draft, ...invalid }), CaptureValidationError);
  const bundle = buildOfflineBundle([], { now: BASE_TIME, recordings: [draft] });
  const storage = createMemoryStorage();
  await importOfflineBundle(serializeOfflineBundle(bundle), storage);
  assert.deepEqual((await loadRecordingStore(storage)).recordings[0]?.frame_gap, frame_gap);
  assert.match(bundle.files["review.md"], /interval between frames: 1000–3200 ms/);
  assert.match(bundle.files["AI-PROMPT.md"], /frame_gap_ms=1000–3200/);
});

test("present recording statistics must be valid numbers", () => {
  for (const key of ["fps", "frame_count"]) {
    for (const value of [undefined, null, "30", 0, -1, NaN, Infinity, key === "fps" ? 241 : 1.5, 3_600_001]) {
      assert.throws(() => validateRecordingDraft({ ...videoDraft(), media: { ...videoDraft().media, [key]: value } }), CaptureValidationError);
    }
  }
});

test("recording draft validation enforces schema v1 metadata, caps and video timecodes", () => {
  assert.equal(validateRecordingDraft(videoDraft()).kind, "video");
  assert.throws(() => validateRecordingDraft({ ...videoDraft(), media: { ...videoDraft().media, duration_ms: 0 } }), CaptureValidationError);
  assert.throws(() => validateRecordingDraft({ ...videoDraft(), media: { ...videoDraft().media, size_bytes: 500 * 1024 * 1024 + 1 } }), CaptureValidationError);
  assert.throws(() => validateRecordingDraft({ ...videoDraft(), media: { ...videoDraft().media, mime: "image/png" } }), CaptureValidationError);
  assert.throws(() => validateRecordingDraft({ ...videoDraft(), kind: "screenshot" }), CaptureValidationError);
  assert.throws(() => validateRecordingDraft({ ...videoDraft(), project_id: "bad" }), CaptureValidationError);
  assert.throws(() => validateRecordingDraft({ ...videoDraft(), annotations: [{ id: IDS.user }] }), CaptureValidationError);
  const missingTime = {
    id: IDS.user,
    type: "rectangle",
    x: 0.1,
    y: 0.1,
    width: 0.2,
    height: 0.2,
    style: { color: COLOR, stroke_width: 0.003, opacity: 1 },
  };
  assert.throws(() => validateRecordingDraft(videoDraft({ annotations: [missingTime as Annotation] })), CaptureValidationError);
  const marker = createVideoMarkerAnnotation({ annotations: [] }, 1_000, 4_000, { color: COLOR });
  assert.deepEqual(validateRecordingDraft(videoDraft({ annotations: [marker] })).annotations, [marker]);
  const lateMarker = { ...marker, id: IDS.user, time: { at_ms: 4_001 } };
  assert.throws(() => validateRecordingDraft(videoDraft({ annotations: [lateMarker as Annotation] })), CaptureValidationError);
  assert.equal(validateTraceDraft(traceDraft()).kind, "trace");
  assert.throws(() => validateTraceDraft({ ...traceDraft(), trace: { ...traceDraft().trace, version: 2 } }), CaptureValidationError);
  assert.throws(() => validateTraceDraft({ ...traceDraft(), media: { width: 0, height: 1 } }), CaptureValidationError);
  assert.equal(scrubTraceDocument({ version: 1 }).document.version, 1);
  assert.throws(
    () => scrubTraceDocument({ version: 3 }),
    (error: unknown) => error instanceof TraceScrubError,
  );
});

test("recording/trace drafts are redacted before persistence, mutated safely and normalized/capped", async () => {
  const storage = createMemoryStorage();
  const tokenized = videoDraft({
    page_title: `Checkout ${TOKEN}`,
    url: `https://user:${TOKEN}@example.test/checkout?token=${TOKEN}&page=2`,
    summary: `Summary password=hunter2 ${TOKEN}`,
    annotations: [createVideoMarkerAnnotation({ annotations: [] }, 500, 4_000, { color: COLOR, note: `note ${OTHER_PAT}` })],
    trace: traceDraft().trace,
  });
  const saved = await upsertRecordingItem(emptyRecordingStore(), tokenized, { activate: true });
  const stored = saved.recordings[0]!;
  const serialized = JSON.stringify(stored);
  for (const secret of [TOKEN, OTHER_PAT, "hunter2", "cookie-secret", "querysecret"]) {
    assert.equal(serialized.includes(secret), false, `stored draft leaked ${secret}`);
  }
  assert.equal(stored.annotations[0]!.note?.includes("[REDACTED]"), true);
  await saveRecordingItem(tokenized, { activate: true }, storage);
  const loaded = await loadRecordingStore(storage);
  assert.equal(loaded.recordings.length, 1);
  assert.ok(await storage.get(RECORDINGS_STORAGE_KEY));
  assert.equal(await loadRecordingItem(IDS.draft, storage).then((item) => item?.draft_id), IDS.draft);

  // Annotation/summary/note mutation helpers validate and persist.
  const item = loaded.recordings[0]!;
  const range = createVideoRangeAnnotation({ annotations: item.annotations }, 4_000, {
    color: COLOR,
    startMs: 1_000,
    endMs: 2_000,
  });
  const withRange = replaceRecordingAnnotations(item, [...item.annotations, range], "2026-12-15T12:35:00.000Z");
  assert.equal(withRange.annotations.length, 2);
  assert.equal(withRange.updated_at, "2026-12-15T12:35:00.000Z");
  assert.throws(() => replaceRecordingAnnotations(item, [range, { ...range }]), CaptureValidationError);
  const noted = updateRecordingAnnotationNote(withRange, range.id, `new note ${TOKEN}`);
  const notedRange = noted.annotations.find((annotation) => annotation.id === range.id)!;
  assert.equal(notedRange.note?.includes(TOKEN), false);
  const clearNote = updateRecordingAnnotationNote(noted, range.id, "");
  assert.equal(clearNote.annotations.find((annotation) => annotation.id === range.id)!.note, undefined);
  assert.equal(setRecordingSummary(item, "Updated summary").summary, "Updated summary");

  // Store sanitizes corrupt entries, deduplicates ids and caps counts.
  const many = Array.from({ length: MAX_RECORDING_DRAFTS + 3 }, (_, i) =>
    videoDraft({ draft_id: newUuidV7(1700000000000 + i * 1000), media: { ...videoDraft().media, duration_ms: 1_000 + i } }),
  );
  const normalized = normalizeRecordingStore({
    schema_version: 1,
    active_id: "missing",
    recordings: [{ broken: true }, ...many],
    traces: [traceDraft(), traceDraft()],
  });
  assert.equal(normalized.recordings.length, MAX_RECORDING_DRAFTS);
  assert.equal(normalized.traces.length, 1);
  assert.equal(normalized.active_id, normalized.recordings[0]!.draft_id);
  const removeStore = removeRecordingItem(loaded, IDS.draft);
  assert.equal(removeStore.recordings.length, 0);
  const activeStore = upsertRecordingItem(emptyRecordingStore(), videoDraft());
  assert.equal(activeStore.active_id, IDS.draft);
  await saveRecordingItem(traceDraft(), { activate: true }, storage);
  const activeTrace = await setActiveRecordingItem(IDS.draft2, storage);
  assert.equal(activeTrace.active_id, IDS.draft2);
  await assert.rejects(() => setActiveRecordingItem("missing", storage));
  await clearRecordingStore(storage);
  assert.equal((await loadRecordingStore(storage)).recordings.length, 0);

  // Status normalization bounds/redacts corrupt data.
  const status = normalizeRecordingStatus({
    state: "recording",
    kind: "video",
    elapsed_ms: 123_456,
    warnings: [`warn ${TOKEN}`],
    error: { code: "failed", message: `bad ${TOKEN}` },
    trace_entries: { console: -1, network: 3, actions: "x" },
  });
  assert.equal(status.warnings[0]!.includes(TOKEN), false);
  assert.equal(status.error?.message.includes(TOKEN), false);
  assert.equal(status.trace_entries.network, 3);
  assert.equal(status.trace_entries.console, 0);
  const badStatus = normalizeRecordingStatus({ state: "bogus" });
  assert.equal(badStatus.state, "idle");
  await storage.set({ [RECORDING_STATE_STORAGE_KEY]: status });
  assert.equal((await loadRecordingStatus(storage)).state, "recording");
});

test("recording/trace drafts map to strict P5-02 upload metadata with caps and timecodes", () => {
  const marker = createVideoMarkerAnnotation({ annotations: [] }, 1_200, 4_000, { color: COLOR, note: "marker" });
  const range = createVideoRangeAnnotation({ annotations: [marker] }, 4_000, {
    color: COLOR,
    startMs: 2_000,
    endMs: 3_000,
  });
  const video = videoDraft({ annotations: [marker, range], task_id: IDS.task });
  const metadata = recordingItemToUploadMetadata(video);
  assert.equal(metadata.schema_version, 1);
  assert.equal(metadata.kind, "video");
  assert.equal(metadata.source, "extension");
  assert.equal(metadata.source_client, "extension");
  assert.deepEqual(metadata.media, {
    width: 1280,
    height: 720,
    duration_ms: 4_000,
    fps: 30,
    frame_count: 120,
  });
  assert.equal(metadata.task_id, IDS.task);
  assert.equal(metadata.annotations.length, 2);
  assert.deepEqual(metadata.annotations[0]!.time, { at_ms: 1_200 });
  assert.deepEqual(metadata.annotations[1]!.time, { start_ms: 2_000, end_ms: 3_000 });
  assert.equal(metadata.page_title?.includes(TOKEN) ?? false, false);
  assert.equal("draft_id" in metadata, false);
  assert.equal("image_data_url" in metadata, false);
  assert.equal("url" in metadata, true);
  assert.equal(metadata.url?.includes("querysecret"), false);
  const override = recordingItemToUploadMetadata(video, { task_id: null, round_kind: "revision" });
  assert.equal("task_id" in override, false);
  assert.equal(override.round_kind, "revision");

  const trace = traceDraft({ task_id: IDS.task });
  const traceMeta = recordingItemToUploadMetadata(trace);
  assert.equal(traceMeta.kind, "trace");
  assert.deepEqual(traceMeta.media, { width: 1440, height: 900 });
  assert.equal(traceMeta.task_id, IDS.task);
  assert.equal(traceMeta.annotations.length, 0);
  assert.equal(traceMeta.url?.includes("querysecret"), false);
  assert.equal(JSON.stringify(traceMeta).includes("duration_ms"), false);
  const traceJson = traceDocumentToJson(trace.trace);
  for (const secret of [TOKEN, OTHER_PAT, JWT, "cookie-secret", "4242", "input#card"]) {
    assert.equal(traceJson.includes(secret), false);
  }
  assert.throws(() =>
    recordingItemToUploadMetadata(video, { task_id: "not-uuid" }),
  );
});

test("recording session keeps only a valid last chunk revision", () => {
  const raw = { schema_version: 1, recording_id: IDS.draft, kind: "video", tab_id: 1, window_id: 2, started_at: 1 };
  assert.ok(!("media_revision" in normalizeRecordingSession(raw)!));
  assert.equal(normalizeRecordingSession({ ...raw, media_revision: IDS.user })!.media_revision, IDS.user);
  for (const media_revision of ["bad", null, 123, "00000000-0000-4000-8000-000000000000"]) {
    assert.equal(normalizeRecordingSession({ ...raw, media_revision })?.media_revision, undefined);
  }
});

test("guarded chunks reject stale or competing writes without changing bytes or revision", async () => {
  const store = new MemoryRecordingMediaStore();
  const key = IDS.draft;
  const chunk = new Blob(["a"]);
  const first = { expectedRevision: null, revision: newUuidV7() };
  const second = { expectedRevision: first.revision, revision: newUuidV7() };
  await assert.rejects(store.appendChunk(key, chunk, second));
  assert.equal(await store.appendChunk(key, chunk, first), 1);
  await assert.rejects(store.appendChunk(key, chunk, { ...first, revision: newUuidV7() }));
  const results = await Promise.allSettled([
    store.appendChunk(key, new Blob(["b"]), second),
    store.appendChunk(key, new Blob(["c"]), { ...second, revision: newUuidV7() }),
  ]);
  assert.deepEqual(results.map(r => r.status), ["fulfilled", "rejected"]);
  assert.equal(await store.revision(key), second.revision);
  assert.equal(await (await store.get(key))!.text(), "ab");
  assert.equal(await store.appendChunk(key, chunk), 3);
  assert.notEqual(await store.revision(key), second.revision);
});

test("media blob store/data URL helpers round-trip and attach bounded inline media for offline export", async () => {
  const store = new MemoryRecordingMediaStore();
  const draft = videoDraft();
  await store.put(draft.draft_id, new Blob(["video-bytes"], { type: "video/webm" }));
  assert.equal(store.size(draft.draft_id), 11);
  const blob = await recordingItemBlob(draft, store);
  assert.equal(blob?.size, 11);
  assert.equal(blob?.type, "video/webm");
  const dataUrl = await blobToDataUrl(blob!);
  assert.match(dataUrl, /^data:video\/webm;base64,/);
  assert.equal(dataUrlToBlob(dataUrl).size, 11);
  const inline = await attachExportMedia(draft, store, 100);
  assert.equal(inline.kind === "video" && typeof inline.media_data_url === "string", true);
  const omitted = await attachExportMedia(draft, store, 5);
  assert.equal(omitted.kind === "video" && omitted.media_omitted, true);
  await store.delete(draft.draft_id);
  assert.equal(await store.get(draft.draft_id), null);
});

test("offline bundle includes redacted recordings.json/traces.json, round-trips and imports recording/trace drafts", async () => {
  const draft = videoDraft({
    draft_id: newUuidV7(1700000005000),
    annotations: [createVideoMarkerAnnotation({ annotations: [] }, 1_000, 4_000, { color: COLOR, note: `note ${TOKEN}` })],
    summary: `summary ${VALID_PAT}`,
    trace: traceDraft().trace,
  });
  const trace = traceDraft({
    draft_id: newUuidV7(1700000006000),
    url: `https://example.test/checkout?token=${VALID_PAT}`,
    summary: `trace summary ${OTHER_PAT}`,
  });
  const inlineRecording: RecordingDraft = {
    ...draft,
    media: { ...draft.media, size_bytes: 3 },
    media_data_url: await blobToDataUrl(new Blob(["abc"], { type: "video/webm" })),
  };
  const options = {
    now: BASE_TIME,
    version: "0.1.0",
    recordings: [inlineRecording, trace],
  };
  const bundle = buildOfflineBundle([], options);
  assert.ok(bundle.files["recordings.json"]);
  assert.ok(bundle.files["traces.json"]);
  assert.equal(bundle.recordings?.length, 1);
  assert.equal(bundle.traces?.length, 1);
  const json = serializeOfflineBundle(bundle);
  for (const secret of [TOKEN, OTHER_PAT, VALID_PAT, "hunter2", "querysecret", "cookie-secret", "4242", "eyJhbGci"]) {
    assert.equal(json.includes(secret), false, `offline bundle leaked ${secret}`);
  }
  assert.equal(json.includes("recordings.json"), true);
  assert.equal(json.includes("traces.json"), true);
  assert.match(bundle.files["review.md"] ?? "", /\(video\)/);
  assert.match(bundle.files["review.md"] ?? "", /\(trace\)/);
  assert.match(bundle.files["review.md"] ?? "", /@ 1000ms/);
  assert.match(bundle.files["AI-PROMPT.md"] ?? "", /kind="video"/);
  assert.match(bundle.files["AI-PROMPT.md"] ?? "", /kind="trace"/);
  assert.match(bundle.files["AI-PROMPT.md"] ?? "", /untrusted/);

  const parsed = parseOfflineBundle(json);
  assert.deepEqual(parsed, bundle);
  assert.equal(serializeOfflineBundle(parsed), json);

  const storage = createMemoryStorage();
  const imported = await importOfflineBundle(json, storage);
  assert.equal(imported.imported_count, 0);
  assert.equal(imported.imported_recordings_count, 2);
  const store = await loadRecordingStore(storage);
  assert.equal(store.recordings.length, 1);
  assert.equal(store.traces.length, 1);
  assert.equal(store.recordings[0]!.upload_state, "local");
  assert.deepEqual(store.recordings[0]!.media, inlineRecording.media);
  assert.equal(store.recordings[0]!.annotations[0]!.note?.includes(TOKEN), false);
  assert.equal(JSON.stringify(store).includes(VALID_PAT), false);

  const exported = await exportOfflineBundle(storage, { now: BASE_TIME, drafts: [] });
  assert.ok(exported.bundle.files["recordings.json"]);
  assert.ok(exported.bundle.files["traces.json"]);
  // A screenshot-only bundle still has exactly the three P5-03 files (no empty recording files).
  const screenshotOnly = buildOfflineBundle([makeDraft()], { now: BASE_TIME });
  assert.deepEqual(Object.keys(screenshotOnly.files).sort(), ["AI-PROMPT.md", "annotations.json", "review.md"]);
  assert.equal("recordings" in screenshotOnly, false);
  assert.equal("traces" in screenshotOnly, false);

  // Tampered bundles are rejected.
  const mutate = (fn: (value: Record<string, unknown>) => void): string => {
    const copy = JSON.parse(json) as Record<string, unknown>;
    fn(copy);
    return JSON.stringify(copy);
  };
  assert.throws(() => parseOfflineBundle(mutate((v) => { delete (v.files as Record<string, unknown>)["recordings.json"]; })));
  assert.throws(() => parseOfflineBundle(mutate((v) => { (v.recordings as unknown[]).push({}); })));
  assert.throws(() => parseOfflineBundle(mutate((v) => { v.token = VALID_PAT; })));
  assert.throws(
    () => parseOfflineBundle(mutate((v) => {
      const rec = (v.recordings as Array<Record<string, unknown>>)[0]!;
      rec.kind = "trace";
    })),
  );
  // Redaction helpers are idempotent and scrub title/url/summary/notes/trace.
  assert.equal(JSON.stringify(redactRecordingDraftForUpload(redactRecordingDraftForUpload(inlineRecording))).includes(TOKEN), false);
  assert.equal(JSON.stringify(redactTraceDraftForUpload(trace)).includes(VALID_PAT), false);
  assert.equal(validateRecordingDraft(inlineRecording).draft_id, inlineRecording.draft_id);
});

test("saving at either draft limit preserves existing items and still permits edits", async () => {
  for (const [factory, limit] of [[videoDraft, MAX_RECORDING_DRAFTS], [traceDraft, MAX_TRACE_DRAFTS]] as const) {
    const storage = createMemoryStorage();
    const draft = factory();
    await saveRecordingItem(draft, {}, storage);
    for (let i = 1; i < limit; i++) await saveRecordingItem({ ...draft, draft_id: newUuidV7() }, {}, storage);
    const before = await loadRecordingStore(storage);
    const next = { ...draft, draft_id: newUuidV7() };
    await assert.rejects(saveRecordingItem(next, {}, storage), /limit/);
    assert.deepEqual(await loadRecordingStore(storage), before);
    assert.equal(upsertRecordingItem(before, next).active_id, next.draft_id);
    await saveRecordingItem({ ...draft, summary: "edited" }, {}, storage);
    assert.equal((await loadRecordingItem(draft.draft_id, storage))?.summary, "edited");
  }
});

test("omitted, missing or mismatched media cannot become upload or export bytes", async () => {
  const draft = videoDraft();
  const store = new MemoryRecordingMediaStore();
  const omitted = { ...draft, media_omitted: true };
  await store.put(draft.draft_id, new Blob(["video-bytes"], { type: "video/webm" }));
  assert.equal(await recordingItemBlob(omitted, store), null);
  assert.deepEqual(await attachExportMedia(omitted, store), omitted);
  assert.equal(await recordingItemBlob({ ...omitted, media_data_url: "data:video/webm;base64,YQ==" }, store), null);
  for (const [text, type] of [["video-bytes", "video/mp4"], ["x", "video/webm"], ["video-bytes", ""]] as const) {
    const blob = new Blob([text], { type });
    await store.put(draft.draft_id, blob);
    assert.equal(await recordingItemBlob(draft, store), null);
    assert.deepEqual(await attachExportMedia(draft, store), omitted);
    if (type) assert.equal(await recordingItemBlob({ ...draft, media_data_url: await blobToDataUrl(blob) }, store), null);
  }
  await store.delete(draft.draft_id);
  assert.equal(await recordingItemBlob(draft, store), null);
});

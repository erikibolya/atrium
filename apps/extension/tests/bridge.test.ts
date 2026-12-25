import test from "node:test";
import assert from "node:assert/strict";
import {
  CaptureValidationError,
  isUuidV7,
} from "@atrium/annotations";
import {
  DEFAULT_STROKE_WIDTH,
  NotFoundError,
  addAnnotationToDraft,
  clearDraftAnnotations,
  createAnnotationForDraft,
  createDraftFromCapture,
  draftToSubmissionPayload,
  draftToUploadMetadata,
  removeAnnotationFromDraft,
  replaceDraftAnnotations,
  setDraftDestination,
  setDraftSummary,
  updateAnnotationNote,
} from "../src/lib/annotation-bridge.ts";
import { parsePngDataUrl, pngDataUrlToBlob } from "../src/lib/png.ts";
import {
  BASE_DATE,
  BASE_TIME,
  IDS,
  OTHER_PAT,
  VALID_PAT,
  makeDraft,
  makePngBytes,
  makePngDataUrl,
  validViewport,
} from "./helpers.ts";

const COLOR = "#f43f5e";

test("parsePngDataUrl reads natural dimensions and byte size; pngDataUrlToBlob round-trips", () => {
  const bytes = makePngBytes(1440, 900, 20);
  const dataUrl = `data:image/png;base64,${Buffer.from(bytes).toString("base64")}`;
  assert.deepEqual(parsePngDataUrl(dataUrl), {
    mime: "image/png",
    width: 1440,
    height: 900,
    size_bytes: bytes.length,
  });
  const blob = pngDataUrlToBlob(dataUrl);
  assert.equal(blob.type, "image/png");
  assert.equal(blob.size, bytes.length);
  assert.throws(() => parsePngDataUrl("data:image/jpeg;base64,AAAA"), /PNG/);
  assert.throws(() => parsePngDataUrl("data:image/png;base64,not*valid"), /Invalid PNG/);
  const badMagic = new Uint8Array(33);
  badMagic.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  assert.throws(
    () => parsePngDataUrl(`data:image/png;base64,${Buffer.from(badMagic).toString("base64")}`),
    /Invalid PNG/,
  );
  // 1x1 PNG data URL (no full decode needed)
  const tiny = makePngDataUrl(1, 1);
  assert.equal(parsePngDataUrl(tiny).width, 1);
});

test("createDraftFromCapture builds a schema-valid screenshot draft and truncates oversized tab strings", () => {
  const png = makePngDataUrl(1440, 900);
  const draft = createDraftFromCapture({
    draftId: IDS.draft,
    now: BASE_DATE,
    viewport: validViewport(),
    media: { mime: "image/png", size_bytes: makePngBytes(1440, 900).length, width: 1440, height: 900 },
    url: `https://example.test/${"a".repeat(3000)}`,
    page_title: "T".repeat(2000),
    image_data_url: png,
  });
  assert.equal(draft.schema_version, 1);
  assert.equal(draft.draft_id, IDS.draft);
  assert.equal(draft.created_at, BASE_TIME);
  assert.equal(draft.updated_at, BASE_TIME);
  assert.equal(draft.kind, "screenshot");
  assert.equal(draft.source, "extension");
  assert.equal(draft.project_id, null);
  assert.equal(draft.task_id, null);
  assert.equal(draft.url.length, 2048);
  assert.equal(draft.page_title.length, 1024);
  assert.equal(draft.image_data_url, png);
  assert.equal(draft.upload_state, "local");
  assert.deepEqual(draft.annotations, []);
  assert.equal(draft.summary, "");

  const generated = createDraftFromCapture({
    now: BASE_DATE,
    viewport: validViewport(),
    media: { mime: "image/png", size_bytes: 100, width: 10, height: 10 },
    url: "https://example.test",
    page_title: "Example",
    image_data_url: png,
  });
  assert.equal(isUuidV7(generated.draft_id), true);
  assert.throws(
    () =>
      createDraftFromCapture({
        draftId: IDS.draft,
        now: BASE_DATE,
        viewport: validViewport(),
        media: { mime: "image/png", size_bytes: 100, width: 10, height: 10 },
        url: "https://example.test",
        page_title: "Example",
        image_data_url: "data:image/jpeg;base64,AAAA",
      }),
    CaptureValidationError,
  );
});

test("createAnnotationForDraft builds every shape with normalized clamped coordinates", () => {
  const draft = makeDraft();
  const rectangle = createAnnotationForDraft(
    draft,
    { type: "rectangle", start: { x: 0.4, y: 0.45 }, end: { x: 0.1, y: 0.2 } },
    { color: COLOR },
  );
  assert.equal(rectangle.type, "rectangle");
  assert.equal(rectangle.style.color, COLOR);
  assert.equal(rectangle.style.stroke_width, DEFAULT_STROKE_WIDTH);
  assert.equal(rectangle.style.opacity, 1);
  assert.equal(isUuidV7(rectangle.id), true);
  if (rectangle.type === "rectangle") {
    assert.equal(rectangle.x, 0.1);
    assert.equal(rectangle.y, 0.2);
    assert.ok(Math.abs(rectangle.width - 0.3) < 1e-9);
    assert.ok(Math.abs(rectangle.height - 0.25) < 1e-9);
  }

  const ellipse = createAnnotationForDraft(
    draft,
    { type: "ellipse", start: { x: -1, y: -1 }, end: { x: 2, y: 2 } },
    { color: "#14b8a6", stroke_width: 0.005, opacity: 0.8 },
  );
  assert.equal(ellipse.type, "ellipse");
  if (ellipse.type === "ellipse") assert.deepEqual([ellipse.x, ellipse.y, ellipse.width, ellipse.height], [0, 0, 1, 1]);
  assert.equal(ellipse.style.opacity, 0.8);

  const arrow = createAnnotationForDraft(
    draft,
    { type: "arrow", from: { x: -0.2, y: 0.5 }, to: { x: 1.5, y: 1.2 } },
    { color: COLOR },
  );
  if (arrow.type === "arrow") {
    assert.deepEqual(arrow.from, { x: 0, y: 0.5 });
    assert.deepEqual(arrow.to, { x: 1, y: 1 });
  } else {
    assert.fail("expected arrow");
  }

  const freehand = createAnnotationForDraft(
    draft,
    { type: "freehand", points: [{ x: -1, y: 0.5 }, { x: 0.2, y: 0.3 }, { x: 2, y: 2 }] },
    { color: COLOR, note: "trace here" },
  );
  assert.equal(freehand.type, "freehand");
  if (freehand.type === "freehand") {
    assert.equal(freehand.closed, false);
    assert.deepEqual(freehand.points[0], { x: 0, y: 0.5 });
    assert.deepEqual(freehand.points[2], { x: 1, y: 1 });
  }
  assert.equal(freehand.note, "trace here");

  const pin1 = createAnnotationForDraft(draft, { type: "pin", point: { x: 0.3, y: 0.3 } }, { color: COLOR });
  assert.equal(pin1.type, "pin");
  if (pin1.type === "pin") assert.equal(pin1.number, 1);
  const pin2 = createAnnotationForDraft(
    { annotations: [pin1], kind: "screenshot" },
    { type: "pin", point: { x: 1.4, y: -0.2 } },
    { color: COLOR },
  );
  if (pin2.type === "pin") {
    assert.equal(pin2.number, 2);
    assert.deepEqual([pin2.x, pin2.y], [1, 0]);
  } else {
    assert.fail("expected pin");
  }
});

test("createAnnotationForDraft rejects zero-size shapes, short freehand strokes and invalid style", () => {
  const draft = makeDraft();
  assert.throws(
    () => createAnnotationForDraft(draft, { type: "rectangle", start: { x: 0.1, y: 0.1 }, end: { x: 0.1, y: 0.2 } }, { color: COLOR }),
    CaptureValidationError,
  );
  assert.throws(
    () => createAnnotationForDraft(draft, { type: "ellipse", start: { x: 0.1, y: 0.1 }, end: { x: 0.2, y: 0.1 } }, { color: COLOR }),
    CaptureValidationError,
  );
  assert.throws(
    () => createAnnotationForDraft(draft, { type: "freehand", points: [{ x: 0.1, y: 0.1 }] }, { color: COLOR }),
    CaptureValidationError,
  );
  assert.throws(
    () => createAnnotationForDraft(draft, { type: "pin", point: { x: 0.2, y: 0.2 } }, { color: "red" }),
    CaptureValidationError,
  );
  assert.throws(
    () => createAnnotationForDraft(draft, { type: "pin", point: { x: 0.2, y: 0.2 } }, { color: COLOR, note: "n".repeat(4001) }),
    CaptureValidationError,
  );
});

test("draft mutation helpers validate, persist timestamps and enforce notes/limits", () => {
  const draft = makeDraft();
  const rectangle = createAnnotationForDraft(
    draft,
    { type: "rectangle", start: { x: 0.1, y: 0.2 }, end: { x: 0.4, y: 0.45 } },
    { color: COLOR, id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e40" },
  );
  const added = addAnnotationToDraft(draft, rectangle, "2026-12-15T12:35:00.000Z");
  assert.equal(added.annotations.length, 1);
  assert.equal(draft.annotations.length, 0); // immutable input
  assert.equal(added.updated_at, "2026-12-15T12:35:00.000Z");
  assert.throws(() => addAnnotationToDraft(added, rectangle), CaptureValidationError);

  const noted = updateAnnotationNote(added, rectangle.id, "Button overlaps footer", "2026-12-15T12:36:00.000Z");
  assert.equal(noted.annotations[0]!.note, "Button overlaps footer");
  assert.equal(noted.updated_at, "2026-12-15T12:36:00.000Z");
  assert.equal(added.annotations[0]!.note, undefined);
  const cleared = updateAnnotationNote(noted, rectangle.id, "");
  assert.equal("note" in cleared.annotations[0]!, false);
  assert.throws(() => updateAnnotationNote(added, "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99", "x"), NotFoundError);
  assert.throws(() => updateAnnotationNote(added, rectangle.id, "x".repeat(4001)), CaptureValidationError);

  const summarized = setDraftSummary(added, "Checkout button overlaps footer.");
  assert.equal(summarized.summary, "Checkout button overlaps footer.");
  assert.throws(() => setDraftSummary(added, "x".repeat(4001)), CaptureValidationError);

  const removed = removeAnnotationFromDraft(noted, rectangle.id);
  assert.deepEqual(removed.annotations, []);
  assert.throws(() => removeAnnotationFromDraft(added, "missing"), NotFoundError);

  const second = createAnnotationForDraft(
    { annotations: added.annotations, kind: "screenshot" },
    { type: "pin", point: { x: 0.5, y: 0.5 } },
    { color: COLOR },
  );
  const replaced = replaceDraftAnnotations(added, [rectangle, second]);
  assert.equal(replaced.annotations.length, 2);
  assert.throws(
    () =>
      replaceDraftAnnotations(added, [
        { ...rectangle, x: 2 } as typeof rectangle,
      ]),
    (error: unknown) =>
      error instanceof CaptureValidationError &&
      error.issues.some((issue) => issue.path === "/annotations/0/x" && issue.code === "invalid_coordinate"),
  );
  const duplicatePin = { ...second, id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e41" };
  assert.throws(
    () => replaceDraftAnnotations(added, [second, duplicatePin]),
    CaptureValidationError,
  );
  assert.throws(
    () => replaceDraftAnnotations(added, undefined as unknown as []),
    CaptureValidationError,
  );
});

test("draftToUploadMetadata emits P5-02 metadata, omits local-only data and redacts secrets", () => {
  const draft = makeDraft({
    summary: `Fix overlap with password=hunter2 and ${VALID_PAT}`,
    page_title: `Checkout ${OTHER_PAT}`,
    url: `https://user:pass@example.test/checkout?token=abc123&tab=1`,
  });
  const rect = createAnnotationForDraft(
    draft,
    { type: "rectangle", start: { x: 0.1, y: 0.2 }, end: { x: 0.4, y: 0.45 } },
    { color: COLOR },
  );
  const noted = updateAnnotationNote(
    addAnnotationToDraft(draft, rect),
    rect.id,
    `This button contains ${VALID_PAT} and Authorization: Bearer abcdef123456`,
  );
  const payload = draftToSubmissionPayload(noted, { task_id: IDS.task });
  const metadata = draftToUploadMetadata(noted, { task_id: IDS.task });
  assert.deepEqual(payload, metadata);
  assert.equal(metadata.schema_version, 1);
  assert.equal(metadata.kind, "screenshot");
  assert.equal(metadata.source, "extension");
  assert.equal(metadata.task_id, IDS.task);
  assert.equal(metadata.source_client, "extension");
  assert.equal(metadata.summary?.includes("hunter2"), false);
  assert.equal(metadata.summary?.includes(VALID_PAT), false);
  assert.equal(metadata.summary?.includes("[REDACTED]"), true);
  assert.equal(metadata.page_title?.includes(OTHER_PAT), false);
  assert.equal(metadata.url?.includes("pass@"), false);
  assert.equal(metadata.url?.includes("abc123"), false);
  assert.equal(metadata.url?.includes("tab=1"), true);
  assert.equal(metadata.annotations.length, 1);
  assert.equal(metadata.annotations[0]!.note?.includes(VALID_PAT), false);
  assert.equal(metadata.annotations[0]!.note?.includes("abcdef123456"), false);
  assert.equal(metadata.annotations[0]!.note?.includes("[REDACTED]"), true);
  assert.equal("note" in metadata.annotations[0]!, true);
  assert.deepEqual(metadata.media, { width: 1440, height: 900 });
  assert.deepEqual(metadata.viewport, noted.viewport);
  assert.equal("draft_id" in metadata, false);
  assert.equal("image_data_url" in metadata, false);
  assert.equal("upload_state" in metadata, false);
  assert.equal("project_id" in metadata, false);
  assert.equal("created_at" in metadata, false);
  assert.equal(JSON.stringify(metadata).includes("data:image/png"), false);
  assert.equal(JSON.stringify(metadata).includes(VALID_PAT), false);
  assert.equal(JSON.stringify(metadata).includes(OTHER_PAT), false);
  // Optional fields are omitted when blank/absent to satisfy strict server DTOs.
  const blank = draftToUploadMetadata(makeDraft({ url: "", page_title: "", summary: "" }));
  assert.equal("url" in blank, false);
  assert.equal("page_title" in blank, false);
  assert.equal("summary" in blank, false);
  assert.equal("task_id" in blank, false);
  assert.throws(() => draftToUploadMetadata(noted, { task_id: "not-a-uuid" }));
  assert.equal(VALID_PAT.length, 51);
});

test("clearDraftAnnotations and setDraftDestination update drafts safely", () => {
  const draft = makeDraft();
  const rect = createAnnotationForDraft(
    draft,
    { type: "pin", point: { x: 0.5, y: 0.5 } },
    { color: COLOR },
  );
  const withAnnotation = addAnnotationToDraft(draft, rect);
  const cleared = clearDraftAnnotations(withAnnotation, "2026-12-15T12:40:00.000Z");
  assert.deepEqual(cleared.annotations, []);
  assert.equal(cleared.updated_at, "2026-12-15T12:40:00.000Z");
  assert.equal(withAnnotation.annotations.length, 1);

  const destined = setDraftDestination(
    draft,
    { project_id: IDS.project, task_id: IDS.task },
    "2026-12-15T12:41:00.000Z",
  );
  assert.equal(destined.project_id, IDS.project);
  assert.equal(destined.task_id, IDS.task);
  assert.equal(destined.updated_at, "2026-12-15T12:41:00.000Z");
  assert.equal(draft.project_id, null);
  assert.throws(() => setDraftDestination(draft, { project_id: "bad" }), CaptureValidationError);
  assert.throws(() => setDraftDestination(draft, { task_id: "bad" }), CaptureValidationError);
  const clearedDest = setDraftDestination(destined, { project_id: null, task_id: null });
  assert.equal(clearedDest.project_id, null);
  assert.equal(clearedDest.task_id, null);
});

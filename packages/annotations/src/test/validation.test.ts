import test from "node:test";
import assert from "node:assert/strict";
import {
  CaptureValidationError,
  MAX_ANNOTATIONS_PER_CAPTURE,
  MAX_FREEHAND_POINTS,
  MAX_NOTE_LENGTH,
  UnsupportedSchemaVersionError,
  assertValidCapture,
  assertValidDraft,
  assertValidRound,
  migrateCapture,
  validateAnnotation,
  validateCapture,
  validateDraft,
  validateRound,
} from "../index.js";
import type { Annotation, ValidationResult } from "../types.js";
import {
  IDS,
  SHA,
  TIMESTAMP,
  annotationsAllShapes,
  arrowAnnotation,
  ellipseAnnotation,
  freehandAnnotation,
  pinAnnotation,
  rectangleAnnotation,
  validCapture,
  validDraft,
  validRound,
  validStyle,
  validVideoCapture,
} from "./fixtures.js";

function expectIssue(result: ValidationResult<unknown>, path: string, code?: string): void {
  assert.equal(result.ok, false, `expected validation failure at ${path}`);
  if (result.ok) return;
  const match = result.issues.some(
    (issue) => issue.path === path && (code === undefined || issue.code === code),
  );
  assert.ok(
    match,
    `expected issue at ${path}${code ? ` (${code})` : ""}, got ${JSON.stringify(result.issues)}`,
  );
}

function mutateCapture(mutator: (capture: Record<string, any>) => void): unknown {
  const capture = structuredClone(validCapture()) as Record<string, any>;
  mutator(capture);
  return capture;
}

test("valid capture, round and draft fixtures pass schema v1 validation", () => {
  assert.equal(validateCapture(validCapture()).ok, true);
  assert.equal(validateCapture(validCapture({ annotations: annotationsAllShapes() })).ok, true);
  assert.equal(validateCapture(validCapture({ summary: undefined })).ok, true);
  assert.equal(validateCapture(validVideoCapture()).ok, true);
  assert.equal(validateRound(validRound()).ok, true);
  assert.equal(validateDraft(validDraft()).ok, true);
});

test("validation does not mutate its input", () => {
  const capture = validCapture();
  const snapshot = structuredClone(capture);
  assert.equal(validateCapture(capture).ok, true);
  assert.deepEqual(capture, snapshot);
});

test("non-finite and out-of-range coordinates fail with invalid_coordinate", () => {
  const cases: Array<[string, Record<string, unknown>]> = [
    ["x NaN", { x: Number.NaN }],
    ["y infinity", { y: Number.POSITIVE_INFINITY }],
    ["x negative", { x: -0.01 }],
    ["y above 1", { y: 1.01 }],
    ["width zero", { width: 0 }],
    ["width negative", { width: -0.1 }],
    ["height zero", { height: 0 }],
    ["width overflows", { x: 0.9, width: 0.2 }],
    ["height overflows", { y: 0.9, height: 0.2 }],
    ["width NaN", { width: Number.NaN }],
  ];
  for (const [label, overrides] of cases) {
    const result = validateAnnotation(rectangleAnnotation(overrides));
    assert.equal(result.ok, false, label);
    if (!result.ok) {
      assert.ok(
        result.issues.every((issue) => issue.code === "invalid_coordinate"),
        `${label}: ${JSON.stringify(result.issues)}`,
      );
    }
  }
  assert.equal(validateAnnotation(ellipseAnnotation({ x: 0.5, width: 0.5 })).ok, true);
  expectIssue(validateAnnotation(ellipseAnnotation({ width: 0 })), "/width", "invalid_coordinate");
});

test("arrow, freehand and pin geometry rules are enforced", () => {
  expectIssue(validateAnnotation(arrowAnnotation({ from: { x: 1.2, y: 0.2 } })), "/from/x", "invalid_coordinate");
  expectIssue(validateAnnotation(arrowAnnotation({ to: { x: 0.2, y: -1 } })), "/to/y", "invalid_coordinate");
  expectIssue(validateAnnotation(arrowAnnotation({ to: { x: 0.2 } as any })), "/to/y", "required");

  expectIssue(validateAnnotation(freehandAnnotation({ points: [{ x: 0.1, y: 0.1 }] })), "/points", "out_of_range");
  expectIssue(validateAnnotation(freehandAnnotation({ closed: undefined as any })), "/closed", "required");
  expectIssue(validateAnnotation(freehandAnnotation({ closed: "no" as any })), "/closed", "invalid_format");
  expectIssue(
    validateAnnotation(freehandAnnotation({ points: [{ x: 0.1, y: 0.1 }, { x: 2, y: 0.2 }] })),
    "/points/1/x",
    "invalid_coordinate",
  );
  const tooMany = Array.from({ length: MAX_FREEHAND_POINTS + 1 }, (_, i) => ({
    x: (i % 100) / 100,
    y: 0.5,
  }));
  expectIssue(validateAnnotation(freehandAnnotation({ points: tooMany })), "/points", "out_of_range");
  assert.equal(validateAnnotation(freehandAnnotation({ closed: true })).ok, true);

  expectIssue(validateAnnotation(pinAnnotation(0)), "/number", "out_of_range");
  expectIssue(validateAnnotation(pinAnnotation(1.5)), "/number", "invalid_format");
  expectIssue(validateAnnotation(pinAnnotation(1, { y: 2 })), "/y", "invalid_coordinate");
  assert.equal(validateAnnotation(pinAnnotation(7)).ok, true);
});

test("duplicate pin numbers and annotation count caps are enforced at capture level", () => {
  const duplicatePins = validCapture({
    annotations: [pinAnnotation(1, { id: IDS.annotation1 }), pinAnnotation(1, { id: IDS.annotation2 })],
  });
  expectIssue(validateCapture(duplicatePins), "/annotations/1/number", "invalid_format");

  const many = Array.from({ length: MAX_ANNOTATIONS_PER_CAPTURE + 1 }, (_, i) =>
    rectangleAnnotation({
      id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${String(1000 + i).padStart(4, "0")}`,
      x: 0.1,
      width: 0.1,
    }),
  );
  expectIssue(validateCapture(validCapture({ annotations: many })), "/annotations", "out_of_range");
});

test("style, note and unknown-field rules are enforced", () => {
  expectIssue(validateAnnotation(rectangleAnnotation({ style: validStyle({ color: "#fff" }) })), "/style/color", "invalid_format");
  expectIssue(validateAnnotation(rectangleAnnotation({ style: validStyle({ color: "red" }) })), "/style/color", "invalid_format");
  assert.equal(validateAnnotation(rectangleAnnotation({ style: validStyle({ color: "#F43F5E" }) })).ok, true);
  expectIssue(validateAnnotation(rectangleAnnotation({ style: validStyle({ stroke_width: 0 }) })), "/style/stroke_width", "out_of_range");
  expectIssue(validateAnnotation(rectangleAnnotation({ style: validStyle({ stroke_width: 1.1 }) })), "/style/stroke_width", "out_of_range");
  expectIssue(validateAnnotation(rectangleAnnotation({ style: validStyle({ opacity: 1.1 }) })), "/style/opacity", "out_of_range");
  expectIssue(validateAnnotation(rectangleAnnotation({ style: validStyle({ opacity: -0.1 }) })), "/style/opacity", "out_of_range");
  expectIssue(validateAnnotation(rectangleAnnotation({ style: undefined as any })), "/style", "required");

  expectIssue(
    validateAnnotation(rectangleAnnotation({ note: "a".repeat(MAX_NOTE_LENGTH + 1) })),
    "/note",
    "too_long",
  );
  assert.equal(validateAnnotation(rectangleAnnotation({ note: "a".repeat(MAX_NOTE_LENGTH) })).ok, true);
  expectIssue(validateAnnotation(rectangleAnnotation({ note: null as any })), "/note", "invalid_format");
  expectIssue(
    validateAnnotation({ ...rectangleAnnotation(), extra: true } as unknown as Annotation),
    "/extra",
    "unknown_field",
  );
  expectIssue(validateAnnotation(rectangleAnnotation({ style: { ...validStyle(), glow: true } as any })), "/style/glow", "unknown_field");
  expectIssue(validateAnnotation({ ...rectangleAnnotation(), type: "text" } as any), "/type", "invalid_enum");
  expectIssue(validateAnnotation(rectangleAnnotation({ id: "0193b7a2-5c1e-4f30-9a44-2b8f1c6d9e30" })), "/id", "invalid_format");
  expectIssue(validateAnnotation(rectangleAnnotation({ id: "ABC" })), "/id", "invalid_format");
  expectIssue(validateAnnotation(null), "", "invalid_format");
});

test("capture identity, version, timestamp and field rules are enforced", () => {
  expectIssue(validateCapture(mutateCapture((c) => (c.schema_version = 2))), "/schema_version", "invalid_enum");
  expectIssue(validateCapture(mutateCapture((c) => delete c.schema_version)), "/schema_version", "required");
  expectIssue(validateCapture(mutateCapture((c) => (c.id = "not-a-uuid"))), "/id", "invalid_format");
  expectIssue(validateCapture(mutateCapture((c) => (c.project_id = "0193b7a2-5c1e-4f30-9a44-2b8f1c6d9e00"))), "/project_id", "invalid_format");
  expectIssue(validateCapture(mutateCapture((c) => delete c.trace_artifact_id)), "/trace_artifact_id", "required");
  expectIssue(validateCapture(mutateCapture((c) => (c.task_id = "nope"))), "/task_id", "invalid_format");
  expectIssue(validateCapture(mutateCapture((c) => (c.kind = "gif"))), "/kind", "invalid_enum");
  expectIssue(validateCapture(mutateCapture((c) => (c.source = "import"))), "/source", "invalid_enum");
  expectIssue(validateCapture(mutateCapture((c) => (c.created_at = "2026-12-15T12:34:56Z"))), "/created_at", "invalid_format");
  expectIssue(validateCapture(mutateCapture((c) => (c.created_at = "2026-02-30T00:00:00.000Z"))), "/created_at", "invalid_format");
  expectIssue(validateCapture(mutateCapture((c) => (c.created_by = { kind: "robot", id: IDS.user }))), "/created_by/kind", "invalid_enum");
  expectIssue(validateCapture(mutateCapture((c) => (c.url = "x".repeat(2049)))), "/url", "too_long");
  expectIssue(validateCapture(mutateCapture((c) => (c.summary = "x".repeat(4001)))), "/summary", "too_long");
  expectIssue(validateCapture(mutateCapture((c) => (c.extra = true))), "/extra", "unknown_field");
  assert.equal(validateCapture(mutateCapture((c) => delete c.summary)).ok, true);
  assert.equal(validateCapture(mutateCapture((c) => (c.created_at = TIMESTAMP))).ok, true);
});

test("viewport and media metadata validation", () => {
  expectIssue(validateCapture(mutateCapture((c) => (c.viewport.width = 0))), "/viewport/width", "out_of_range");
  expectIssue(validateCapture(mutateCapture((c) => (c.viewport.height = 1.5))), "/viewport/height", "out_of_range");
  expectIssue(validateCapture(mutateCapture((c) => (c.viewport.device_scale_factor = 0))), "/viewport/device_scale_factor", "out_of_range");
  expectIssue(validateCapture(mutateCapture((c) => (c.viewport.scroll_x = Number.NaN))), "/viewport/scroll_x", "invalid_format");
  expectIssue(validateCapture(mutateCapture((c) => delete c.viewport.scroll_y)), "/viewport/scroll_y", "required");

  expectIssue(validateCapture(mutateCapture((c) => (c.media.sha256 = "sha256:ABC"))), "/media/sha256", "invalid_format");
  expectIssue(validateCapture(mutateCapture((c) => (c.media.mime = "IMAGE/PNG"))), "/media/mime", "invalid_format");
  expectIssue(validateCapture(mutateCapture((c) => (c.media.size_bytes = 0))), "/media/size_bytes", "out_of_range");
  expectIssue(validateCapture(mutateCapture((c) => (c.media.width = -1))), "/media/width", "out_of_range");
  expectIssue(validateCapture(mutateCapture((c) => delete c.media.duration_ms)), "/media/duration_ms", "required");
  expectIssue(validateCapture(mutateCapture((c) => delete c.media.fps)), "/media/fps", "required");
  expectIssue(validateCapture(mutateCapture((c) => delete c.media.frame_count)), "/media/frame_count", "required");
  expectIssue(validateCapture(mutateCapture((c) => (c.media.fps = 0))), "/media/fps", "out_of_range");
  expectIssue(validateCapture(mutateCapture((c) => (c.media.frame_count = 1.5))), "/media/frame_count", "out_of_range");
  // screenshot captures may carry optional video metadata
  assert.equal(validateCapture(mutateCapture((c) => (c.media.fps = 30))).ok, true);
});

test("video captures require duration and timecoded annotations within duration", () => {
  const video = validVideoCapture();
  expectIssue(
    validateCapture({ ...video, media: { ...video.media, duration_ms: null } }),
    "/media/duration_ms",
    "required",
  );
  expectIssue(
    validateCapture({ ...video, annotations: [rectangleAnnotation()] }),
    "/annotations/0/time",
    "required",
  );
  expectIssue(
    validateCapture({
      ...video,
      annotations: [rectangleAnnotation({ time: { start_ms: 15500, end_ms: 12000 } })],
    }),
    "/annotations/0/time/start_ms",
    "out_of_range",
  );
  expectIssue(
    validateCapture({
      ...video,
      annotations: [rectangleAnnotation({ time: { start_ms: 12000, end_ms: 20001 } })],
    }),
    "/annotations/0/time/end_ms",
    "out_of_range",
  );
  expectIssue(
    validateCapture({
      ...video,
      annotations: [pinAnnotation(1, { time: { at_ms: 20001 } })],
    }),
    "/annotations/0/time/at_ms",
    "out_of_range",
  );
  expectIssue(
    validateCapture({
      ...video,
      annotations: [pinAnnotation(1, { time: { at_ms: 1.5 } })],
    }),
    "/annotations/0/time/at_ms",
    "invalid_format",
  );
  expectIssue(
    validateCapture({
      ...video,
      annotations: [pinAnnotation(1, { time: { at_ms: 1, start_ms: 0, end_ms: 10 } as any })],
    }),
    "/annotations/0/time",
    "invalid_format",
  );
  expectIssue(
    validateCapture({
      ...video,
      annotations: [pinAnnotation(1, { time: {} as any })],
    }),
    "/annotations/0/time/start_ms",
    "required",
  );
  assert.equal(
    validateCapture({
      ...video,
      annotations: [pinAnnotation(1, { time: { at_ms: 20000 } })],
    }).ok,
    true,
  );
});

test("trace captures require a trace artifact reference or JSON media", () => {
  const media = {
    artifact_id: IDS.artifact,
    sha256: SHA,
    mime: "application/json",
    size_bytes: 100,
    width: 1,
    height: 1,
    duration_ms: null,
    fps: null,
    frame_count: null,
  };
  expectIssue(
    validateCapture(validCapture({ kind: "trace", media: { ...media, mime: "image/png" } })),
    "/trace_artifact_id",
    "required",
  );
  assert.equal(
    validateCapture(validCapture({ kind: "trace", media })).ok,
    true,
  );
  assert.equal(
    validateCapture(validCapture({ kind: "trace", trace_artifact_id: IDS.traceArtifact })).ok,
    true,
  );
});

test("issues are sorted deterministically by (location, path, code)", () => {
  const broken = mutateCapture((c) => {
    c.kind = "nope";
    c.url = 42;
    c.annotations[0].x = 5;
    c.viewport.width = 0;
  });
  const result = validateCapture(broken);
  assert.equal(result.ok, false);
  if (result.ok) return;
  const keys = result.issues.map((issue) => `${issue.location}|${issue.path}|${issue.code}`);
  const sorted = [...keys].sort();
  assert.deepEqual(keys, sorted);
  assert.deepEqual(result.issues.map((issue) => issue.path), [
    "/annotations/0/x",
    "/kind",
    "/url",
    "/viewport/width",
  ]);
  for (const issue of result.issues) assert.equal(issue.location, "body");
});

test("round validation checks fields and artifact references", () => {
  expectIssue(validateRound({ ...validRound(), round_number: 0 }), "/round_number", "out_of_range");
  expectIssue(validateRound({ ...validRound(), kind: "proofing" }), "/kind", "invalid_enum");
  expectIssue(validateRound({ ...validRound(), previous_round_id: "bad" }), "/previous_round_id", "invalid_format");
  expectIssue(
    validateRound({ ...validRound(), artifacts: [{ kind: "annotated_png", artifact_id: IDS.artifact, sha256: "sha256:bad" }] }),
    "/artifacts/0/sha256",
    "invalid_format",
  );
  expectIssue(
    validateRound({ ...validRound(), artifacts: [{ kind: "thumbnail", artifact_id: IDS.artifact, sha256: SHA }] }),
    "/artifacts/0/kind",
    "invalid_enum",
  );
  assert.equal(
    validateRound({ ...validRound(), kind: "proof", run_id: IDS.run, round_number: 2, previous_round_id: IDS.round }).ok,
    true,
  );
});

test("draft validation checks offline storage shape", () => {
  expectIssue(validateDraft({ ...validDraft(), image_data_url: "data:image/jpeg;base64,AAAA" }), "/image_data_url", "invalid_format");
  expectIssue(validateDraft({ ...validDraft(), upload_state: "sent" }), "/upload_state", "invalid_enum");
  expectIssue(validateDraft({ ...validDraft(), kind: "video" }), "/kind", "invalid_enum");
  expectIssue(validateDraft({ ...validDraft(), project_id: "bad" }), "/project_id", "invalid_format");
  expectIssue(validateDraft({ ...validDraft(), summary: "x".repeat(4001) }), "/summary", "too_long");
  expectIssue(validateDraft({ ...validDraft(), extra: 1 }), "/extra", "unknown_field");
  assert.equal(validateDraft({ ...validDraft(), project_id: IDS.project, task_id: IDS.task }).ok, true);
  assert.equal(validateDraft({ ...validDraft(), upload_state: "failed", last_error: "network" }).ok, true);
});

test("assert helpers throw CaptureValidationError; migrateCapture handles versions", () => {
  assert.equal(assertValidCapture(validCapture()).id, IDS.capture);
  assert.equal(assertValidRound(validRound()).id, IDS.round);
  assert.equal(assertValidDraft(validDraft()).draft_id, IDS.draft);
  assert.throws(
    () => assertValidCapture(validCapture({ id: "bad" })),
    (error: unknown) =>
      error instanceof CaptureValidationError &&
      error.issues.length === 1 &&
      error.issues[0]!.path === "/id",
  );
  assert.throws(
    () => migrateCapture(validCapture({ schema_version: 2 })),
    (error: unknown) =>
      error instanceof UnsupportedSchemaVersionError && error.found === 2 && error.supported[0] === 1,
  );
  assert.throws(() => migrateCapture({}), CaptureValidationError);
  assert.throws(() => migrateCapture(null), CaptureValidationError);
  assert.equal(migrateCapture(validCapture()).id, IDS.capture);
});

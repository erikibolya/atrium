import test from "node:test";
import assert from "node:assert/strict";
import {
  CAPTURE_SCHEMA_ID,
  CaptureValidationError,
  UnsupportedSchemaVersionError,
  draftToCapture,
  parseCapture,
  parseDraft,
  parseRound,
  serializeCapture,
  serializeDraft,
  serializeRound,
  stableStringify,
} from "../index.js";
import {
  IDS,
  SHA,
  TIMESTAMP,
  validCapture,
  validDraft,
  validRound,
  validVideoCapture,
} from "./fixtures.js";

test("stableStringify sorts object keys recursively while preserving arrays", () => {
  const value = { b: 1, a: { d: 2, c: [{ f: 1, e: 2 }] }, skip: undefined };
  assert.equal(
    stableStringify(value),
    '{"a":{"c":[{"e":2,"f":1}],"d":2},"b":1}',
  );
  assert.equal(
    stableStringify(value, { pretty: true }),
    '{\n  "a": {\n    "c": [\n      {\n        "e": 2,\n        "f": 1\n      }\n    ],\n    "d": 2\n  },\n  "b": 1\n}',
  );
  assert.equal(stableStringify([undefined, { b: 1, a: 2 }]), '[null,{"a":2,"b":1}]');
  assert.equal(typeof CAPTURE_SCHEMA_ID, "string");
  assert.match(CAPTURE_SCHEMA_ID, /^https:\/\//);
});

test("capture serialization round-trips and is key-order independent", () => {
  const capture = validCapture();
  const json = serializeCapture(capture);
  assert.equal(json, stableStringify(capture));
  assert.deepEqual(parseCapture(json), capture);

  const shuffledKeys = Object.fromEntries(Object.entries(capture).reverse());
  assert.equal(serializeCapture(shuffledKeys as typeof capture), json);

  const pretty = serializeCapture(capture, { pretty: true });
  assert.ok(pretty.includes("\n  \"annotations\""));
  assert.deepEqual(parseCapture(pretty), capture);
  assert.deepEqual(parseCapture(serializeCapture(validVideoCapture())).kind, "video");
});

test("round and draft serialization round-trip", () => {
  const round = validRound();
  assert.deepEqual(parseRound(serializeRound(round)), round);
  const draft = validDraft();
  assert.deepEqual(parseDraft(serializeDraft(draft)), draft);
  // Key ordering puts schema_version last alphabetically but parsing is unaffected.
  assert.ok(serializeDraft(draft).endsWith('"viewport":{"device_scale_factor":1,"height":900,"scroll_x":0,"scroll_y":0,"width":1440}}'));
});

test("serialization and parsing reject invalid payloads with typed errors", () => {
  assert.throws(() => serializeCapture(validCapture({ id: "bad" })), CaptureValidationError);
  assert.throws(() => serializeRound(validRound({ round_number: 0 })), CaptureValidationError);
  assert.throws(() => serializeDraft(validDraft({ image_data_url: "nope" })), CaptureValidationError);
  assert.throws(
    () => parseCapture("{not json"),
    (error: unknown) =>
      error instanceof CaptureValidationError &&
      error.issues[0]!.code === "invalid_format" &&
      error.issues[0]!.path === "",
  );
  assert.throws(
    () => parseCapture(JSON.stringify({ ...validCapture(), schema_version: 99 })),
    (error: unknown) => error instanceof UnsupportedSchemaVersionError && error.found === 99,
  );
  assert.throws(() => parseRound("[]"), CaptureValidationError);
  assert.throws(() => parseDraft("null"), CaptureValidationError);
});

test("draftToCapture materializes wire capture with artifact metadata and cloned annotations", () => {
  const draft = validDraft({ summary: "Checkout button overlaps footer." });
  draft.annotations[0] = {
    id: draft.annotations[0]!.id,
    type: "arrow",
    from: { x: 0.1, y: 0.2 },
    to: { x: 0.3, y: 0.4 },
    style: draft.annotations[0]!.style,
    note: draft.annotations[0]!.note,
  };
  const capture = draftToCapture(draft, {
    project_id: IDS.project,
    round_id: IDS.round,
    artifact_id: IDS.artifact,
    sha256: SHA,
    created_by: { kind: "user", id: IDS.user },
    task_id: IDS.task,
  });
  assert.equal(capture.schema_version, 1);
  assert.equal(capture.id, IDS.draft);
  assert.equal(capture.project_id, IDS.project);
  assert.equal(capture.task_id, IDS.task);
  assert.equal(capture.run_id, null);
  assert.equal(capture.round_id, IDS.round);
  assert.equal(capture.kind, "screenshot");
  assert.equal(capture.source, "extension");
  assert.equal(capture.created_at, TIMESTAMP);
  assert.equal(capture.summary, "Checkout button overlaps footer.");
  assert.equal(capture.trace_artifact_id, null);
  assert.deepEqual(capture.media, {
    artifact_id: IDS.artifact,
    sha256: SHA,
    mime: "image/png",
    size_bytes: 48213,
    width: 1440,
    height: 900,
    duration_ms: null,
    fps: null,
    frame_count: null,
  });
  assert.equal("image_data_url" in capture, false);
  assert.equal("draft_id" in capture, false);
  assert.equal("upload_state" in capture, false);
  // annotations are deep-cloned
  const originalAnnotation = draft.annotations[0]!;
  capture.annotations[0]!.note = "changed on wire";
  assert.equal(originalAnnotation.note, "Button overlaps the footer");
  assert.equal("image_data_url" in capture, false);
});

test("draftToCapture omits empty summary and supports id/summary overrides", () => {
  const draft = validDraft({ summary: "" });
  const capture = draftToCapture(draft, {
    id: IDS.capture,
    project_id: IDS.project,
    round_id: IDS.round,
    artifact_id: IDS.artifact,
    sha256: SHA,
    created_by: { kind: "user", id: IDS.user },
    created_at: TIMESTAMP,
  });
  assert.equal(capture.id, IDS.capture);
  assert.equal("summary" in capture, false);
  assert.equal(capture.task_id, null);

  const withSummary = draftToCapture(draft, {
    project_id: IDS.project,
    round_id: IDS.round,
    artifact_id: IDS.artifact,
    sha256: SHA,
    created_by: { kind: "user", id: IDS.user },
    summary: "Override summary",
  });
  assert.equal(withSummary.summary, "Override summary");
  assert.throws(
    () =>
      draftToCapture(draft, {
        project_id: IDS.project,
        round_id: IDS.round,
        artifact_id: "bad",
        sha256: SHA,
        created_by: { kind: "user", id: IDS.user },
      }),
    CaptureValidationError,
  );
});

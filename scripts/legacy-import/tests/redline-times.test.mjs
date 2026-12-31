import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { buildOutputs, convertRaw } from "../lib/transform.mjs";
import { checkBundle } from "../lib/integrity.mjs";
import { readSessions } from "../source/redline.mjs";

const created = "2026-10-01T10:00:00.000Z";
const submitted = "2026-10-01T11:00:00.000Z";
const resolved = "2026-10-01T12:00:00.000Z";
const updated = "2026-10-01T13:00:00.000Z";
const root = path.resolve(import.meta.dirname, "../fixtures/artifacts");
const project = { id: "p", name: "Visual" };
const meta = { id: "s", status: "open", created_at: created, image_width: 1, image_height: 1 };
function convert(extra = {}, annotations = {}) {
  return buildOutputs(convertRaw({
    schema: "atrium.legacy.redline.export.v1", exported_at: updated, projects: [project],
    sessions: [{ id: "s", project_id: "p", meta: { ...meta, ...extra }, annotations,
      files: [{ path: "redline/session-image/screenshot.png", mime: "image/png" }] }],
  }, { artifactRoot: root }));
}

test("open session archives intake at creation with explicit missing submission", () => {
  const { payload, plan } = convert({ updated_at: updated });
  assert.equal(payload.tasks[0].status, "backlog");
  assert.equal(payload.rounds[0].created_at, created);
  assert.deepEqual(payload.captures[0].legacy_times, { submitted_at: null, updated_at: updated, resolved_at: null });
  assert.ok(plan.warnings.some(w => w.code === "submitted_at_inferred_from_created_at" && w.legacy_id === "s"));
});

test("directory source preserves distinct dates including annotation-only submission", t => {
  const tmp = fs.mkdtempSync(path.join(import.meta.dirname, "redline-times-"));
  t.after(() => fs.rmSync(tmp, { recursive: true, force: true }));
  const dir = path.join(tmp, "sessions/s");
  fs.mkdirSync(dir, { recursive: true });
  fs.copyFileSync(path.join(root, "redline/session-image/screenshot.png"), path.join(dir, "screenshot.png"));
  fs.writeFileSync(path.join(tmp, "project.json"), JSON.stringify({ project, exported_at: updated }));
  fs.writeFileSync(path.join(dir, "meta.json"), JSON.stringify({ ...meta, project_id: "p", image: "screenshot.png",
    status: "resolved", updated_at: updated, resolved_at: resolved }));
  fs.writeFileSync(path.join(dir, "annotations.json"), JSON.stringify({ session: "s", annotations: [], submitted_at: submitted }));
  const { payload, plan } = buildOutputs(convertRaw(readSessions(tmp), { artifactRoot: tmp }));
  assert.ok(plan.warnings.some(w => w.code === "submitted_at_from_annotations" && w.legacy_id === "s"));
  assert.equal(payload.tasks[0].legacy_updated_at, updated);
  assert.equal(payload.rounds[0].created_at, submitted);
  assert.deepEqual(payload.captures[0].legacy_times, { submitted_at: submitted, updated_at: updated, resolved_at: resolved });
});

test("reject bad or conflicting times and verify previous v1 chronology independently", () => {
  for (const extra of [{ updated_at: "invalid" }, { submitted_at: created, created_at: submitted },
    { submitted_at: submitted, resolved_at: created }, { updated_at: created, created_at: submitted }]) {
    assert.equal(convert(extra).ok, false);
  }
  assert.equal(convert({ submitted_at: submitted }, { submitted_at: updated }).ok, false);
  const { payload, manifest, plan } = convert({ status: "submitted", submitted_at: submitted });
  assert.equal(payload.tasks[0].legacy_updated_at, undefined);
  const verify = () => checkBundle(payload, manifest, plan);
  const c = payload.captures[0];
  for (const change of [{ updated_at: updated }, { submitted_at: null }, { resolved_at: created },
    { resolved_at: "invalid" }, { unknown: null }]) {
    const original = c.legacy_times;
    c.legacy_times = { ...original, ...change };
    assert.ok(verify().length);
    c.legacy_times = original;
  }
  delete c.legacy_times;
  payload.tasks[0].legacy_updated_at = submitted;
  assert.deepEqual(verify(), []);
  payload.tasks[0].legacy_updated_at = payload.rounds[0].created_at = "2026-10-01T09:00:00.000Z";
  assert.ok(verify().length);
});

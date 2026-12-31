import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { buildOutputs, convertRaw, writeOutputs } from "../lib/transform.mjs";
import { sha256Prefixed } from "../lib/util.mjs";
import { verifyDirectory } from "../lib/verify.mjs";

const artifactRoot = path.resolve(import.meta.dirname, "../fixtures/artifacts");
const created = "2026-01-01T10:00:00.000Z";
const submitted = "2026-01-01T11:00:00.000Z";
const updated = "2026-01-01T12:00:00.000Z";
const base = { exported_at: updated, projects: [{ id: "p", name: "Synthetic" }] };
const agent = { ...base, schema: "atrium.legacy.agentatrium.export.v1",
  tasks: ["ready", "running"].map(status => ({ id: status, project_id: "p", title: "Test", status })) };
const redline = { ...base, schema: "atrium.legacy.redline.export.v1",
  sessions: ["meta", "annotation", "missing"].map(id => ({
    id, project_id: "p", meta: { id, status: "open", created_at: created, updated_at: updated,
      image_width: 1, image_height: 1, ...(id === "meta" ? { submitted_at: submitted } : {}) },
    annotations: id === "annotation" ? { submitted_at: submitted } : {},
    files: [{ path: "redline/session-image/screenshot.png", mime: "image/png" }],
  })) };

function historical(source) {
  const result = convertRaw(source, { artifactRoot });
  const { tasks, rounds, captures } = result.payload;
  if (source === agent) {
    for (const task of tasks) delete task.legacy_status;
  } else {
    for (const capture of captures) delete capture.legacy_times;
    for (const task of tasks) {
      if (task.legacy_id === "meta") task.legacy_updated_at = submitted;
      else delete task.legacy_updated_at;
    }
    for (const round of rounds) round.created_at = round.legacy_id === "meta" ? submitted : created;
    result.warnings = result.warnings.filter(w => !w.code.startsWith("submitted_at_"));
    result.counts.import.warnings = result.warnings.length;
  }
  return result;
}

function publish(t, source, result) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "previous-history-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const inputPath = path.join(root, "export.json");
  fs.writeFileSync(inputPath, JSON.stringify(source));
  const dir = path.join(root, "bundle");
  const bundle = buildOutputs(result);
  assert.ok(writeOutputs(dir, bundle).ok, JSON.stringify(bundle.errors));
  assert.ok(verifyDirectory(dir).verified);
  return { dir, inputPath, bundle };
}

// Plan hashes from running the original 9fcf95c3 converter on the inputs above.
for (const [source, hash] of [
  [agent, "sha256:df3711a2d81113ce55abb4d8a9db28e8af88c05895810c18658b10a5fc96bc11"],
  [redline, "sha256:96c91787309444f7f7c9b688c5162ebac90c65d056b0bbb6060e542fd8f7f32c"],
]) {
  test(`verify --input preserves historical hashes and warnings: ${source.schema}`, t => {
    const { dir, inputPath, bundle } = publish(t, source, historical(source));
    assert.equal(sha256Prefixed(bundle.planBytes), hash);
    const cli = spawnSync(process.execPath, [path.join(import.meta.dirname, "../cli.mjs"),
      "verify", "--dir", dir, "--input", inputPath, "--artifact-root", artifactRoot, "--json"], { encoding: "utf8" });
    assert.equal(cli.status, 0, cli.stdout + cli.stderr);
    const report = JSON.parse(cli.stdout);
    assert.equal(report.hashes.plan_sha256, sha256Prefixed(bundle.planBytes));
    assert.equal(report.hashes.payload_sha256, bundle.outputs.payload_sha256);
    assert.equal(report.warnings, bundle.warnings.length);
  });
}

test("reject mixed generations and independently rehashed edits", t => {
  for (const [source, edit] of [
    [agent, r => { r.payload.tasks[0].legacy_status = r.payload.tasks[0].legacy_id; }],
    [agent, r => { r.warnings[0].detail = "changed"; }],
    [redline, r => { r.payload.tasks[0].title = "changed"; }],
    [redline, r => { r.payload.captures.find(c => c.legacy_id === "missing").legacy_times =
      { submitted_at: null, updated_at: null, resolved_at: null }; }],
  ]) {
    const result = historical(source);
    edit(result);
    const { dir, inputPath } = publish(t, source, result);
    const report = verifyDirectory(dir, { inputPath, artifactRoot });
    assert.ok(report.errors.some(e => e.code === "input_conversion_mismatch"));
  }
});

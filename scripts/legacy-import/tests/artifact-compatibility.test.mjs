import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { MAX_BUNDLE_BYTES, mimeCap, storedArtifactIssue } from "../lib/artifacts.mjs";
import { checkBundle } from "../lib/integrity.mjs";
import { buildOutputs, convertRaw, writeOutputs } from "../lib/transform.mjs";
import { verifyDirectory } from "../lib/verify.mjs";
import { readSessions } from "../source/redline.mjs";
import { screenshot } from "./helpers/png.mjs";
import { sha256Prefixed } from "../lib/util.mjs";

const stamp = "2026-01-01T00:00:00Z";
const base = {
  schema: "atrium.legacy.agentatrium.export.v1", exported_at: stamp,
  projects: [{ id: "p", name: "Demo" }],
};
function scratch(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "artifact-compat-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}
function file(root, bytes, mime) {
  fs.writeFileSync(path.join(root, "data"), bytes);
  return buildOutputs(convertRaw({
    ...base, artifacts: [{ id: "a", project_id: "p", kind: "manifest", path: "data", mime }],
  }, { artifactRoot: root }));
}

test("empty optional Markdown is audited without staging IDs or zero-byte blobs", t => {
  const result = buildOutputs(convertRaw({
    ...base, schema: "atrium.legacy.redline.export.v1",
    sessions: [{ id: "s", project_id: "p", meta: { created_at: stamp }, files: [],
      annotations: { session: "s", annotations: [] }, review_md: "", ai_prompt_md: "" }],
  }));
  assert.ok(result.ok, JSON.stringify(result.errors));
  assert.deepEqual(result.manifest.counts, { artifacts: 0, blobs: 0, total_bytes: 0 });
  assert.equal(result.plan.id_map.some(e => e.entity_kind === "artifact"), false);
  for (const field of ["review_md", "ai_prompt_md"]) {
    assert.ok(result.plan.warnings.some(w => w.code === "empty_inline_artifact_skipped" &&
      w.entity === "artifact" && w.path === `/sessions/0/${field}` && w.legacy_id.endsWith(`:${field}`)));
  }
  const out = path.join(scratch(t), "out");
  assert.ok(writeOutputs(out, result).ok);
  assert.ok(verifyDirectory(out, { converted: result }).verified);
});

test("Redline directory replay skips only the empty sibling and retains nonempty review bytes", t => {
  const root = scratch(t);
  const dir = path.join(root, "sessions", "s");
  fs.mkdirSync(dir, { recursive: true });
  const png = screenshot(10, 10);
  fs.writeFileSync(path.join(root, "project.json"), JSON.stringify({ project: base.projects[0], exported_at: stamp }));
  fs.writeFileSync(path.join(dir, "meta.json"), JSON.stringify({
    id: "s", project_id: "p", created_at: stamp, image: "screenshot.png", image_width: 10, image_height: 10,
    size_bytes: png.length, sha256: sha256Prefixed(png),
  }));
  fs.writeFileSync(path.join(dir, "screenshot.png"), png);
  fs.writeFileSync(path.join(dir, "review.md"), " \n");
  fs.writeFileSync(path.join(dir, "AI-PROMPT.md"), "");
  const convert = () => buildOutputs(convertRaw(readSessions(root), { artifactRoot: root }));
  const result = convert();
  assert.ok(result.ok, JSON.stringify(result.errors));
  assert.deepEqual(result.plan.warnings.filter(w => w.code === "empty_inline_artifact_skipped"), [{
    code: "empty_inline_artifact_skipped", entity: "artifact", legacy_id: "s:ai_prompt_md", path: "/sessions/0/ai_prompt_md",
  }]);
  const review = result.payload.artifacts.find(a => a.kind === "legacy_review");
  assert.equal(result.blobs.get(review.storage_key).toString(), " \n");
  const out = path.join(scratch(t), "out");
  assert.ok(writeOutputs(out, result).ok);
  assert.ok(verifyDirectory(out, { converted: convert() }).verified);
  fs.writeFileSync(path.join(dir, "AI-PROMPT.md"), "<html>");
  assert.equal(convert().ok, false);
});

for (const [mime, bytes] of [
  ["application/pdf", "%PDF-1.7"], ["image/svg+xml", "<?xml version='1.0'?><svg/>"],
  ["text/html", " ".repeat(600) + "<HtMl>"], ["text/css", "body { color: red }"],
]) {
  test(`reject ${mime} before planning, including undeclared or disguised content`, t => {
    const root = scratch(t);
    for (const declared of [mime, undefined, "text/plain"]) {
      const result = file(root, bytes, declared);
      assert.equal(result.ok, false);
      assert.ok(result.errors.some(e => ["unsupported_artifact_mime", "artifact_mime_mismatch"].includes(e.code)));
      assert.equal(result.plan, undefined);
    }
    assert.ok(storedArtifactIssue(Buffer.from(bytes), "text/plain"));
    assert.equal(mimeCap(mime), 0);
  });
}

test("migration caps include the transfer ceiling; empty and unportable text fails closed", t => {
  const root = scratch(t);
  assert.equal(MAX_BUNDLE_BYTES, 64 << 20);
  for (const type of ["image/png", "image/jpeg", "image/webp", "image/gif"]) assert.equal(mimeCap(type), 25 << 20);
  for (const type of ["video/mp4", "video/webm"]) assert.equal(mimeCap(type), 64 << 20);
  for (const type of ["application/json", "text/plain"]) assert.equal(mimeCap(type), 5 << 20);
  assert.equal(storedArtifactIssue(Buffer.alloc(0), "text/plain"), "artifact_empty");
  for (const text of ["", "\ufeff", "a\0b", "\x7f"]) assert.equal(file(root, text, "text/plain").ok, false);
  for (const json of ["true", "42", "null", "[".repeat(33) + "]".repeat(33)]) {
    assert.equal(file(root, json, "application/json").ok, false);
  }
  assert.ok(file(root, "a\r\n\tb", "text/plain").ok);
  assert.ok(file(root, '[{"a":"b"}]', "application/json").ok);
  assert.ok(file(root, "[".repeat(32) + '"[{:}]"' + "]".repeat(32), "application/json").ok);
  assert.equal(file(root, "[" + "0,".repeat(500_000) + "0]", "application/json").ok, false);
});

test("offline integrity rejects zero sizes even with matching counts, and unsupported MIME", t => {
  const { payload, manifest, plan } = file(scratch(t), "data", "text/plain");
  for (const a of [payload.artifacts[0], manifest.artifacts[0]]) a.mime = "text/css";
  assert.ok(checkBundle(payload, manifest, plan).some(e => e.code === "unsupported_artifact_mime"));
  for (const a of [payload.artifacts[0], manifest.artifacts[0]]) {
    a.mime = "text/plain";
    a.size_bytes = 0;
  }
  manifest.blobs[0].size_bytes = manifest.counts.total_bytes = plan.counts.import.artifact_bytes = 0;
  assert.ok(checkBundle(payload, manifest, plan).some(e => e.code === "artifact_empty"));
});

test("manifest counts unique bytes once and rejects conflicting types and aggregate overflow", t => {
  const root = scratch(t);
  const paths = ["first", "first", "second"];
  for (const name of paths) fs.writeFileSync(path.join(root, name), name);
  const { payload, manifest, plan } = buildOutputs(convertRaw({
    ...base, artifacts: paths.map((name, i) => ({ id: `a${i}`, project_id: "p", kind: "video", path: name })),
  }, { artifactRoot: root }));
  const first = sha256Prefixed("first");
  function resize(extra) {
    for (const a of [...payload.artifacts, ...manifest.artifacts, ...manifest.blobs]) {
      a.size_bytes = (32 << 20) + (a.sha256 === first ? extra : 0);
    }
    manifest.counts.total_bytes = plan.counts.import.artifact_bytes = (64 << 20) + extra;
    for (const a of [...payload.artifacts, ...manifest.artifacts]) a.mime = "video/mp4";
    return checkBundle(payload, manifest, plan);
  }
  assert.deepEqual(resize(0), []);
  for (const list of [payload.artifacts, manifest.artifacts]) list.find(a => a.sha256 === first).mime = "video/webm";
  assert.ok(checkBundle(payload, manifest, plan).some(e => e.code === "artifact_manifest_mismatch"));
  assert.ok(resize(1).some(e => e.code === "artifact_manifest_mismatch"));
});

test("offline verification distinguishes owner activation from server dry-run", t => {
  const result = buildOutputs(convertRaw(base, { activateKnowledge: true, ownerApprovalLabel: "Owner" }));
  const out = path.join(scratch(t), "out");
  assert.ok(writeOutputs(out, result).ok);
  const report = verifyDirectory(out);
  assert.equal(report.verified, true);
  assert.equal(report.verification_scope, "offline");
  assert.deepEqual(report.offline_only_reasons, ["knowledge_activation"]);
  assert.equal(report.media_validation, "no_media");
});

test("historical media replay checks signatures only and preserves the original bytes", t => {
  const root = scratch(t);
  const png = fs.readFileSync(path.join(import.meta.dirname, "../fixtures/artifacts/redline/session-image/screenshot.png"));
  const result = file(root, png, "image/png");
  const out = path.join(root, "out");
  assert.ok(writeOutputs(out, result).ok);
  const report = verifyDirectory(out, { converted: result });
  assert.equal(report.verified, true);
  assert.equal(report.verification_scope, "offline");
  assert.equal(report.media_validation, "signature_only");
  assert.deepEqual(fs.readFileSync(path.join(out, result.manifest.blobs[0].path)), png);
});

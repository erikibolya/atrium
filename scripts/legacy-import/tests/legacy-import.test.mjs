import test from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { convertInput, writeOutputs, loadUserMapFile, OUTPUT_FILES } from "../lib/transform.mjs";
import { verifyDirectory } from "../lib/verify.mjs";
import { stableJson, sha256Prefixed, storageKeyForSha256Hex } from "../lib/util.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const scriptDir = path.resolve(here, "..");
const repoRoot = path.resolve(scriptDir, "..", "..");
const cli = path.join(scriptDir, "cli.mjs");
const fixtures = path.join(scriptDir, "fixtures");
const agentExport = path.join(fixtures, "agentatrium-export.json");
const redlineExport = path.join(fixtures, "redline-export.json");
const userMap = path.join(fixtures, "user-map.json");

function runCli(args) {
  const result = spawnSync(process.execPath, [cli, ...args], {
    cwd: repoRoot,
    encoding: "utf8",
  });
  let json = null;
  if (args.includes("--json") && result.stdout.trim()) {
    try {
      json = JSON.parse(result.stdout);
    } catch {
      json = null;
    }
  }
  return { status: result.status, stdout: result.stdout, stderr: result.stderr, json };
}

function tempDir(prefix) {
  return fs.mkdtempSync(path.join(os.tmpdir(), `atrium-legacy-import-${prefix}-`));
}

function listFilesRecursive(root) {
  const files = [];
  function walk(current, relative) {
    for (const entry of fs.readdirSync(current, { withFileTypes: true })) {
      const full = path.join(current, entry.name);
      const rel = relative ? `${relative}/${entry.name}` : entry.name;
      if (entry.isDirectory()) walk(full, rel);
      else if (entry.isFile()) files.push(rel);
    }
  }
  walk(root, "");
  return files.sort();
}

function snapshotTree(root) {
  const out = {};
  for (const rel of listFilesRecursive(root)) {
    out[rel] = crypto.createHash("sha256").update(fs.readFileSync(path.join(root, rel))).digest("hex");
  }
  return out;
}

function readAllText(root) {
  return listFilesRecursive(root).map((rel) => fs.readFileSync(path.join(root, rel), "utf8")).join("\n");
}

const FAKE_SECRETS = [
  "TEST_FAKE_BEARER_123456",
  "TEST_FAKE_DB_PASSWORD",
  "TEST_FAKE_PASSWORD_12345",
  "TEST_FAKE_TOKEN_998877",
  "FAKE_PBKDF2_HASH_0123456789",
  "FAKE_PBKDF2_HASH_OTHER",
  "FAKE_STAMP_0123456789",
  "TEST_FAKE_PROMPT_TOKEN",
  "SECRET_PROMPT_SHOULD_NOT_BE_COPIED",
  "TEST_FAKE_TASK_TOKEN_1234",
  "TEST_FAKE_GUIDANCE_TOKEN",
  "TEST_FAKE_RUN_BEARER_555",
  "TEST_FAKE_EVENT_BEARER_777",
  "FAKE_EVENT_HASH",
  "TEST_FAKE_KEY_111",
  "TEST_FAKE_KNOWLEDGE_TOKEN",
  "TEST_FAKE_URL_TOKEN_444",
  "TEST_FAKE_NOTE_TOKEN_555",
  "TEST_FAKE_ANNOTATION_TOKEN_666",
  "TEST_FAKE_REVIEW_TOKEN_777",
  "TEST_FAKE_AI_BEARER_888",
  "TEST_FAKE_TRACE_BEARER_333",
  "TEST_FAKE_TRACE_TOKEN_222",
  "D:\\dev\\secret-repo",
  "C:\\Users\\erik\\secret.txt",
  "/home/erik/secret/verify.err",
];

test("AgentAtrium plan is dry-run, deterministic, and reports counts/warnings/idempotency keys", () => {
  const before = snapshotTree(fixtures);
  const first = runCli(["plan", "--input", agentExport, "--user-map", userMap, "--json"]);
  assert.equal(first.status, 0, first.stderr);
  assert.equal(first.json.ok, true);
  assert.equal(first.json.deterministic, true);
  assert.equal(first.json.counts.import.projects, 2);
  assert.equal(first.json.counts.import.tasks, 5);
  assert.equal(first.json.counts.import.goals, 1);
  assert.equal(first.json.counts.import.accounts.mapped, 2);
  assert.equal(first.json.counts.import.accounts.unmapped, 2);
  assert.equal(first.json.counts.import.memberships.mapped, 3);
  assert.equal(first.json.counts.import.memberships.skipped, 1);
  assert.equal(first.json.counts.import.knowledge_documents.proposed, 2);
  assert.equal(first.json.counts.import.knowledge_documents.active, 0);
  assert.equal(first.json.counts.import.runs, 1);
  assert.equal(first.json.counts.import.run_events, 1);
  assert.equal(first.json.counts.import.design_studies, 1);
  assert.equal(first.json.counts.import.design_variants, 2);
  assert.equal(first.json.counts.import.design_decisions, 1);
  assert.equal(first.json.counts.import.artifacts, 3);
  assert.equal(first.json.counts.import.artifact_blobs, 3);
  assert.ok(first.json.counts.import.warnings > 0);
  assert.match(first.json.outputs.payload_sha256, /^sha256:[0-9a-f]{64}$/);
  assert.match(first.json.outputs.artifact_manifest_sha256, /^sha256:[0-9a-f]{64}$/);

  const warningCodes = new Set(first.json.warnings.map((warning) => warning.code));
  for (const expected of [
    "legacy_ready_mapped_to_backlog_to_avoid_autoqueue",
    "legacy_running_mapped_to_backlog_to_avoid_autoqueue",
    "legacy_active_knowledge_downgraded_to_proposed",
    "legacy_global_admin_not_granted",
    "host_repo_path_omitted",
    "host_worktree_path_omitted",
    "secret_field_removed",
    "unmapped_account_membership_skipped",
    "legacy_member_without_review_mapped_to_viewer",
    "text_truncated",
  ]) {
    assert.ok(warningCodes.has(expected), `missing warning ${expected}`);
  }

  const second = runCli(["plan", "--input", agentExport, "--user-map", userMap, "--json"]);
  assert.equal(second.status, 0);
  assert.deepEqual(first.json.outputs, second.json.outputs);
  assert.deepEqual(first.json.counts, second.json.counts);
  assert.deepEqual(snapshotTree(fixtures), before, "dry-run must not write to fixture/input tree");
});

test("AgentAtrium write/verify produces deterministic redacted payloads, artifacts and manifests", () => {
  const outDir = tempDir("agent-write");
  const out1 = path.join(outDir, "one");
  const out2 = path.join(outDir, "two");
  const beforeFixtures = snapshotTree(fixtures);
  try {
    const write1 = runCli(["write", "--input", agentExport, "--user-map", userMap, "--out", out1, "--json"]);
    assert.equal(write1.status, 0, write1.stdout + write1.stderr);
    assert.equal(write1.json.ok, true);
    const write2 = runCli(["write", "--input", agentExport, "--user-map", userMap, "--out", out2, "--json"]);
    assert.equal(write2.status, 0);
    assert.deepEqual(write1.json.outputs, write2.json.outputs);
    assert.deepEqual(snapshotTree(out1), snapshotTree(out2), "output must be byte-deterministic");
    assert.deepEqual(snapshotTree(fixtures), beforeFixtures, "input tree must stay read-only");

    const payload = JSON.parse(fs.readFileSync(path.join(out1, "import-payload.json"), "utf8"));
    const plan = JSON.parse(fs.readFileSync(path.join(out1, "import-plan.json"), "utf8"));
    const manifest = JSON.parse(fs.readFileSync(path.join(out1, "artifact-manifest.json"), "utf8"));
    assert.equal(payload.schema, "atrium.legacy-import.payload.v1");
    assert.equal(plan.schema, "atrium.legacy-import.plan.v1");
    assert.equal(manifest.schema, "atrium.legacy-import.artifact-manifest.v1");

    // Deterministic UUIDv7 ids and unique dedupe keys.
    const seenIds = new Set();
    const seenDedupe = new Set();
    for (const entry of plan.id_map) {
      assert.match(entry.atrium_id, /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
      assert.match(entry.dedupe_key, /^agentatrium:[a-z_]+:/);
      assert.ok(!seenIds.has(entry.atrium_id), "duplicate deterministic UUID");
      seenIds.add(entry.atrium_id);
      assert.ok(!seenDedupe.has(entry.dedupe_key), "duplicate dedupe key");
      seenDedupe.add(entry.dedupe_key);
    }
    for (const project of payload.projects) {
      assert.equal(project.dedupe_key, `agentatrium:project:${project.legacy_id}`);
      assert.ok(!("repo_path" in project));
    }

    // Accounts: mapped existing ids only, unmapped disabled, no password/hash material.
    const erik = payload.accounts.find((account) => account.legacy_id === "acct-erik");
    assert.equal(erik.status, "mapped");
    assert.equal(erik.mapped_account_id, "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01");
    const former = payload.accounts.find((account) => account.legacy_id === "acct-unmapped");
    assert.equal(former.status, "unmapped_disabled");
    assert.equal(former.mapped_account_id, null);
    assert.ok(payload.memberships.every((membership) => membership.account_id !== null));
    assert.equal(payload.accounts.some((account) => "password_hash" in account || "security_stamp" in account), false);

    // Tasks/goals mapping and safe status normalization.
    const goal = payload.tasks.find((task) => task.legacy_id === "task-goal");
    const child = payload.tasks.find((task) => task.legacy_id === "task-child-1");
    const ready = payload.tasks.find((task) => task.legacy_id === "task-child-2");
    assert.equal(goal.status, "backlog");
    assert.equal(child.parent_task_id, goal.id);
    assert.equal(child.status, "done");
    assert.equal(ready.status, "backlog");
    assert.deepEqual(ready.depends_on_task_ids, [child.id]);
    assert.equal(payload.goals.length, 1);
    assert.equal(payload.goals[0].task_id, goal.id);
    assert.equal(payload.goals[0].child_count, 2);
    assert.equal(payload.tasks.some((task) => task.status === "ready" || task.status === "running"), false);
    assert.equal(payload.tasks.find((task) => task.legacy_id === "task-child-2").kind, "design_study");

    // Knowledge default Proposed, role-scope non-canonical skipped, body bounded.
    assert.ok(payload.knowledge_documents.every((doc) => doc.status === "proposed"));
    const activeLegacy = payload.knowledge_documents.find((doc) => doc.legacy_id === "know-active");
    assert.equal(activeLegacy.status, "proposed");
    assert.ok(Buffer.byteLength(activeLegacy.body, "utf8") <= 8192);
    const roleDoc = payload.knowledge_documents.find((doc) => doc.legacy_id === "know-role");
    assert.equal(roleDoc.role_key, "programmer");
    assert.equal(payload.knowledge_documents.some((doc) => doc.legacy_id === "know-unsupported-role"), false);

    // Design study mapping.
    const study = payload.design_studies[0];
    assert.equal(study.status, "awaiting_decision");
    assert.equal(study.variants.length, 2);
    assert.equal(study.variants.find((variant) => variant.legacy_id === "var-2").status, "approved");
    assert.equal(study.decisions.length, 1);
    assert.equal(study.decisions[0].decision, "approve_variant");
    assert.equal(study.decisions[0].variant_id, study.variants.find((variant) => variant.legacy_id === "var-2").id);

    // Redaction across payload, report and artifact blobs.
    const allText = readAllText(out1);
    for (const secret of FAKE_SECRETS) {
      assert.equal(allText.includes(secret), false, `secret leaked: ${secret}`);
    }
    assert.ok(allText.includes("[REDACTED]"));
    assert.ok(allText.includes("[REDACTED_HOST_PATH]"));
    const logArtifact = payload.artifacts.find((artifact) => artifact.legacy_id === "art-log");
    const logText = fs.readFileSync(path.join(out1, "artifacts", logArtifact.storage_key), "utf8");
    assert.ok(logText.includes("Authorization: [REDACTED]"));
    assert.ok(!logText.includes("TEST_FAKE_BEARER_123456"));
    const event = payload.run_events[0];
    assert.equal(event.payload.authorization, undefined);
    assert.equal(event.payload.password_hash, undefined);
    assert.equal(event.payload.nested.api_key, undefined);
    assert.equal(event.payload.nested.ok, true);

    // Verify mode with and without input.
    const verify = runCli(["verify", "--dir", out1, "--input", agentExport, "--user-map", userMap, "--json"]);
    assert.equal(verify.status, 0, verify.stdout);
    assert.equal(verify.json.ok, true);
    assert.equal(verify.json.verified, true);
    assert.deepEqual(verify.json.errors, []);
    assert.equal(verify.json.hashes.payload_sha256, write1.json.outputs.payload_sha256);
    const verifyNoInput = runCli(["verify", "--dir", out1, "--json"]);
    assert.equal(verifyNoInput.status, 0);
  } finally {
    fs.rmSync(outDir, { recursive: true, force: true });
  }
});

test("Knowledge activation requires explicit owner approval and is recorded in the plan", () => {
  const outDir = tempDir("knowledge");
  const out = path.join(outDir, "out");
  try {
    const denied = runCli(["plan", "--input", agentExport, "--activate-knowledge", "--json"]);
    assert.equal(denied.status, 1);
    assert.equal(denied.json.errors[0].code, "owner_approval_required");
    const invalid = runCli(["plan", "--input", agentExport, "--owner-approval", "Owner", "--json"]);
    assert.equal(invalid.status, 1);
    assert.equal(invalid.json.errors[0].code, "invalid_options");

    const activated = runCli([
      "write", "--input", agentExport, "--out", out,
      "--activate-knowledge", "--owner-approval", "Erik owner 2026-12-16", "--json",
    ]);
    assert.equal(activated.status, 0, activated.stdout);
    assert.equal(activated.json.counts.import.knowledge_documents.active, 1);
    assert.equal(activated.json.counts.import.knowledge_documents.proposed, 1);
    const payload = JSON.parse(fs.readFileSync(path.join(out, "import-payload.json"), "utf8"));
    const activeDoc = payload.knowledge_documents.find((doc) => doc.legacy_id === "know-active");
    assert.equal(activeDoc.status, "active");
    assert.equal(activeDoc.activation_approval.approved_by_label, "Erik owner 2026-12-16");
    assert.equal(payload.policy.knowledge_activation.approved_by_label, "Erik owner 2026-12-16");
    const verify = runCli([
      "verify", "--dir", out, "--input", agentExport,
      "--activate-knowledge", "--owner-approval", "Erik owner 2026-12-16", "--json",
    ]);
    assert.equal(verify.status, 0, verify.stdout);
  } finally {
    fs.rmSync(outDir, { recursive: true, force: true });
  }
});

test("Redline sanitized sessions map to tasks, captures, rounds, annotations and redacted artifacts", () => {
  const outDir = tempDir("redline");
  const out = path.join(outDir, "out");
  try {
    const plan = runCli(["plan", "--input", redlineExport, "--user-map", userMap, "--json"]);
    assert.equal(plan.status, 0, plan.stdout);
    assert.equal(plan.json.counts.import.projects, 1);
    assert.equal(plan.json.counts.import.tasks, 3);
    assert.equal(plan.json.counts.import.captures, 2);
    assert.equal(plan.json.counts.import.rounds, 2);
    assert.equal(plan.json.counts.import.annotations, 8);
    assert.equal(plan.json.counts.import.artifacts, 7);
    assert.equal(plan.json.counts.import.artifact_blobs, 5, "identical PNG bytes must share one blob");
    const warningCodes = new Set(plan.json.warnings.map((warning) => warning.code));
    for (const code of [
      "annotation_coordinate_clamped",
      "annotation_missing_timecode_skipped",
      "capture_media_missing",
      "artifact_text_redacted",
    ]) {
      assert.ok(warningCodes.has(code), `missing warning ${code}`);
    }
    const withoutUserMap = runCli(["plan", "--input", redlineExport, "--json"]);
    assert.equal(withoutUserMap.status, 0);
    assert.equal(withoutUserMap.json.counts.import.accounts.unmapped, 1);
    assert.ok(withoutUserMap.json.warnings.some((warning) => warning.code === "unmapped_redline_creator_actor_uses_system_actor"));

    const write = runCli(["write", "--input", redlineExport, "--user-map", userMap, "--out", out, "--json"]);
    assert.equal(write.status, 0, write.stdout);
    const verify = runCli(["verify", "--dir", out, "--input", redlineExport, "--user-map", userMap, "--json"]);
    assert.equal(verify.status, 0, verify.stdout);

    const payload = JSON.parse(fs.readFileSync(path.join(out, "import-payload.json"), "utf8"));
    const tasks = new Map(payload.tasks.map((task) => [task.legacy_id, task]));
    assert.equal(tasks.get("20261120-100000-checkout-1a2b").status, "review");
    assert.equal(tasks.get("20261120-100000-checkout-1a2b").kind, "visual_task");
    assert.equal(tasks.get("20261121-110000-video-flow-9c8d").status, "done");
    assert.equal(tasks.get("20261122-090000-missing-media-0001").status, "backlog");

    const imageCapture = payload.captures.find((capture) => capture.legacy_id === "20261120-100000-checkout-1a2b");
    assert.equal(imageCapture.kind, "screenshot");
    assert.equal(imageCapture.source, "extension");
    assert.equal(imageCapture.annotations.length, 6);
    const rect = imageCapture.annotations.find((annotation) => annotation.legacy_id.endsWith(":0"));
    assert.equal(rect.type, "rectangle");
    assert.equal(rect.x, 0.069444);
    assert.equal(rect.width, 0.138889);
    assert.equal(rect.height, 0.066667);
    const ellipse = imageCapture.annotations.find((annotation) => annotation.legacy_id.endsWith(":1"));
    assert.equal(ellipse.type, "ellipse");
    const arrow = imageCapture.annotations.find((annotation) => annotation.legacy_id.endsWith(":2"));
    assert.equal(arrow.type, "arrow");
    assert.deepEqual(arrow.from, { x: 0.416667, y: 0.444444 });
    const freehand = imageCapture.annotations.find((annotation) => annotation.legacy_id.endsWith(":3"));
    assert.equal(freehand.type, "freehand");
    assert.equal(freehand.points.length, 3);
    assert.equal(freehand.closed, false);
    const pin = imageCapture.annotations.find((annotation) => annotation.legacy_id.endsWith(":4"));
    assert.equal(pin.type, "pin");
    assert.equal(pin.number, 1);
    assert.equal(pin.note, "Move this up. token=[REDACTED]");
    assert.equal(pin.style.color, "#f59e0b");
    const clamped = imageCapture.annotations.find((annotation) => annotation.legacy_id.endsWith(":5"));
    assert.ok(clamped.x + clamped.width <= 1.000001);
    assert.ok(clamped.y + clamped.height <= 1.000001);
    assert.equal(imageCapture.created_by.kind, "user");
    assert.equal(imageCapture.created_by.id, "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01");

    const videoCapture = payload.captures.find((capture) => capture.legacy_id === "20261121-110000-video-flow-9c8d");
    assert.equal(videoCapture.kind, "video");
    assert.equal(videoCapture.media.duration_ms, 5000);
    assert.equal(videoCapture.media.fps, 30);
    assert.equal(videoCapture.annotations.length, 2, "video annotation without timecode is skipped");
    const timedRange = videoCapture.annotations.find((annotation) => annotation.legacy_id.endsWith(":0"));
    assert.deepEqual(timedRange.time, { start_ms: 1250, end_ms: 2500 });
    const timedPin = videoCapture.annotations.find((annotation) => annotation.legacy_id.endsWith(":1"));
    assert.deepEqual(timedPin.time, { at_ms: 500 });
    assert.equal(timedPin.type, "pin");
    assert.equal(timedPin.number, 1);

    const round = payload.rounds.find((item) => item.legacy_id === "20261120-100000-checkout-1a2b");
    assert.equal(round.kind, "intake");
    assert.equal(round.round_number, 1);
    assert.ok(round.artifacts.some((artifact) => artifact.kind === "annotated_png"));
    assert.ok(round.artifacts.some((artifact) => artifact.kind === "trace"));

    const allText = readAllText(out);
    for (const secret of FAKE_SECRETS) {
      assert.equal(allText.includes(secret), false, `secret leaked: ${secret}`);
    }
    const traceArtifact = payload.artifacts.find((artifact) => artifact.kind === "trace");
    const traceText = fs.readFileSync(path.join(out, "artifacts", traceArtifact.storage_key), "utf8");
    const traceJson = JSON.parse(traceText);
    assert.equal(traceJson.console[0].text, "Authorization: [REDACTED]");
    assert.equal(traceJson.network[0].url, "https://example.test/api?token=[REDACTED]&x=1");
  } finally {
    fs.rmSync(outDir, { recursive: true, force: true });
  }
});

test("Strict validation rejects unknown schema, unknown top-level fields, path traversal and invalid user maps", () => {
  const dir = tempDir("invalid");
  try {
    const unknownSchema = path.join(dir, "unknown.json");
    fs.writeFileSync(unknownSchema, JSON.stringify({ schema: "atrium.legacy.future.v9", exported_at: "2026-12-01T00:00:00Z" }));
    const r1 = runCli(["plan", "--input", unknownSchema, "--json"]);
    assert.equal(r1.status, 1);
    assert.equal(r1.json.errors[0].code, "unknown_schema");

    const extraField = path.join(dir, "extra.json");
    const raw = JSON.parse(fs.readFileSync(agentExport, "utf8"));
    raw.unexpected_top_level = { password: "SHOULD_NOT_APPEAR" };
    fs.writeFileSync(extraField, JSON.stringify(raw));
    const r2 = runCli(["plan", "--input", extraField, "--json"]);
    assert.equal(r2.status, 1);
    assert.equal(r2.json.errors.some((error) => error.code === "unknown_field"), true);
    assert.equal(r2.stdout.includes("SHOULD_NOT_APPEAR"), false);

    const traversal = path.join(dir, "traversal.json");
    const rawTraversal = JSON.parse(fs.readFileSync(redlineExport, "utf8"));
    rawTraversal.sessions[0].files[0].path = "../outside.png";
    fs.writeFileSync(traversal, JSON.stringify(rawTraversal));
    const r3 = runCli(["plan", "--input", traversal, "--artifact-root", path.join(fixtures, "artifacts"), "--json"]);
    assert.equal(r3.status, 1);
    assert.equal(r3.json.errors.some((error) => error.code === "invalid_artifact_path"), true);

    const badMap = path.join(dir, "bad-map.json");
    fs.writeFileSync(badMap, JSON.stringify({ accounts: [{ legacy_id: "acct-erik", account_id: "not-a-uuid" }] }));
    const r4 = runCli(["plan", "--input", agentExport, "--user-map", badMap, "--json"]);
    assert.equal(r4.status, 1);
    assert.equal(r4.json.errors[0].code, "invalid_account_id");

    const missingArtifact = path.join(dir, "missing-artifact.json");
    const rawMissing = JSON.parse(fs.readFileSync(redlineExport, "utf8"));
    rawMissing.sessions[0].files[0].path = "redline/session-image/does-not-exist.png";
    fs.writeFileSync(missingArtifact, JSON.stringify(rawMissing));
    const r5 = runCli(["plan", "--input", missingArtifact, "--artifact-root", path.join(fixtures, "artifacts"), "--json"]);
    assert.equal(r5.status, 1);
    assert.equal(r5.json.errors.some((error) => error.code === "artifact_missing"), true);

    const badUsage = runCli(["plan", "--unknown-option", "x"]);
    assert.equal(badUsage.status, 2);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("Tamper detection: input hash mismatch, output artifact/payload tamper and unexpected files", () => {
  const dir = tempDir("tamper");
  try {
    // Copy fixtures to a scratch input tree and tamper a source artifact.
    const input = path.join(dir, "input");
    fs.mkdirSync(path.join(input, "artifacts"), { recursive: true });
    fs.copyFileSync(agentExport, path.join(input, "agentatrium-export.json"));
    fs.cpSync(path.join(fixtures, "artifacts"), path.join(input, "artifacts"), { recursive: true });
    const tamperedSource = path.join(input, "artifacts", "agentatrium", "verify.log");
    fs.appendFileSync(tamperedSource, "tampered\n");
    const inputTamper = runCli(["plan", "--input", path.join(input, "agentatrium-export.json"), "--json"]);
    assert.equal(inputTamper.status, 1);
    assert.equal(inputTamper.json.errors.some((error) => error.code === "artifact_hash_mismatch"), true);

    // Clean write then tamper output artifact, payload and add extra file.
    const out = path.join(dir, "out");
    const write = runCli(["write", "--input", redlineExport, "--out", out, "--json"]);
    assert.equal(write.status, 0, write.stdout);
    const manifest = JSON.parse(fs.readFileSync(path.join(out, "artifact-manifest.json"), "utf8"));
    const blobPath = path.join(out, manifest.blobs[0].path);
    const originalBytes = fs.readFileSync(blobPath);
    fs.appendFileSync(blobPath, Buffer.from("tamper"));
    const artifactTamper = runCli(["verify", "--dir", out, "--json"]);
    assert.equal(artifactTamper.status, 1);
    assert.equal(artifactTamper.json.errors.some((error) => error.code === "artifact_hash_mismatch" || error.code === "artifact_size_mismatch"), true);
    fs.writeFileSync(blobPath, originalBytes);

    const payloadPath = path.join(out, "import-payload.json");
    const originalPayload = fs.readFileSync(payloadPath, "utf8");
    const payload = JSON.parse(originalPayload);
    payload.tasks[0].title = "Tampered title";
    fs.writeFileSync(payloadPath, JSON.stringify(payload, null, 2) + "\n");
    const payloadTamper = runCli(["verify", "--dir", out, "--json"]);
    assert.equal(payloadTamper.status, 1);
    assert.equal(payloadTamper.json.errors.some((error) => error.code === "payload_hash_mismatch"), true);

    // If tampering also rewrites the plan hash, re-verification against the source still fails.
    const planPath = path.join(out, "import-plan.json");
    const plan = JSON.parse(fs.readFileSync(planPath, "utf8"));
    plan.outputs.payload_sha256 = `sha256:${crypto.createHash("sha256").update(fs.readFileSync(payloadPath)).digest("hex")}`;
    fs.writeFileSync(planPath, JSON.stringify(plan, null, 2) + "\n");
    const noInput = runCli(["verify", "--dir", out, "--json"]);
    assert.equal(noInput.status, 0, "without input, a self-consistent rewritten payload is not detectable");
    const withInput = runCli(["verify", "--dir", out, "--input", redlineExport, "--json"]);
    assert.equal(withInput.status, 1);
    assert.equal(withInput.json.errors.some((error) => error.code === "input_conversion_mismatch"), true);

    // Restore payload and add an unexpected artifact file.
    fs.writeFileSync(payloadPath, originalPayload);
    fs.writeFileSync(path.join(out, "artifacts", "extra.bin"), "extra");
    const extra = runCli(["verify", "--dir", out, "--json"]);
    assert.equal(extra.status, 1);
    assert.equal(extra.json.errors.some((error) => error.code === "unexpected_artifact_file"), true);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("Write refuses non-empty output directories and verify rejects missing output", () => {
  const dir = tempDir("output-guard");
  try {
    const out = path.join(dir, "out");
    fs.mkdirSync(out);
    fs.writeFileSync(path.join(out, "existing.txt"), "keep");
    const refused = runCli(["write", "--input", redlineExport, "--out", out, "--json"]);
    assert.equal(refused.status, 1);
    assert.equal(refused.json.errors[0].code, "output_not_empty");
    assert.equal(fs.readFileSync(path.join(out, "existing.txt"), "utf8"), "keep");
    const missing = runCli(["verify", "--dir", path.join(dir, "does-not-exist"), "--json"]);
    assert.equal(missing.status, 1);
    assert.equal(missing.json.errors[0].code, "output_missing");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

function bundle(t, inputPath) {
  const root = tempDir("offline");
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const out = path.join(root, "bundle");
  const converted = convertInput({ inputPath, userMap: loadUserMapFile(userMap).userMap });
  assert.equal(writeOutputs(out, converted).ok, true);
  assert.equal(verifyDirectory(out).verified, true);
  // Rehash both files so stale checksums cannot mask missing semantic checks.
  function rewrite(change) {
    const [p, m, plan] = [converted.payloadText, converted.manifestText, converted.planText].map(s => JSON.parse(s));
    change(p, m, plan);
    plan.outputs.payload_sha256 = sha256Prefixed(stableJson(p));
    plan.outputs.artifact_manifest_sha256 = sha256Prefixed(stableJson(m));
    for (const [key, obj] of Object.entries({ payload: p, manifest: m, plan })) {
      fs.writeFileSync(path.join(out, OUTPUT_FILES[key]), stableJson(obj));
    }
    const result = verifyDirectory(out);
    assert.equal(result.verified, false, change.toString());
    assert.ok(result.errors.length);
    return result;
  }
  return { root, out, converted, rewrite };
}

test("offline AgentAtrium: recompute identities, graph, ACLs, approval, projections and counts", t => {
  const { rewrite } = bundle(t, agentExport);
  for (const change of [
    (p, m, l) => l.id_map.pop(), (p, m, l) => l.id_map.push(l.id_map[0]),
    (p, m, l) => l.id_map[0].atrium_id = p.projects[0].id,
    p => p.tasks[0].dedupe_key += "-changed", p => p.tasks[0] = p.tasks[1],
    p => p.tasks[0].status = "ready", p => p.tasks[0].title = "x".repeat(201),
    p => p.tasks[0].depends_on_task_ids = [p.tasks[0].id],
    p => p.goals[0].child_count++, p => p.run_events[0].task_id = p.goals[0].task_id,
    p => p.memberships[0].account_id = p.projects[0].id,
    p => p.design_studies[0].decisions[0].variant_id = p.tasks[0].id,
    (p, m, l) => {
      p.knowledge_documents[0].status = "active";
      l.counts.import.knowledge_documents.active++;
      l.counts.import.knowledge_documents.proposed--;
    },
    (p, m, l) => l.counts.import.artifact_bytes++, (p, m, l) => delete l.counts.import.design_variants,
    (p, m) => m.artifacts[0].filename = "../leak", p => p.artifacts = null,
    (p, m, l) => { p.run_events.pop(); l.counts.import.run_events--; },
  ]) rewrite(change);
});

test("offline Redline: session-scoped visual links, annotation copies, bounds and trace", t => {
  const { rewrite } = bundle(t, redlineExport);
  for (const change of [
    p => p.captures[0].round_id = p.rounds.find(r => r.capture_id !== p.captures[0].id).id,
    p => p.captures[0].media.artifact_id = p.captures[1].media.artifact_id,
    p => p.captures[0].media.size_bytes++, p => delete p.captures.find(c => c.trace_artifact_id).trace_artifact_id,
    p => p.rounds[0].artifacts.pop(), p => p.rounds[0].artifacts[0].sha256 = "wrong",
    p => p.captures[0].annotations.pop(), p => p.annotations[0].note = "changed",
    p => {
      const a = p.captures.find(c => c.kind === "video").annotations[0];
      a.time.end_ms = 99999;
      p.annotations.find(b => b.id === a.id).time = a.time;
    },
    (p, m, l) => {
      const i = p.artifacts.findIndex(a => a.kind === "legacy_review");
      p.artifacts.splice(i, 1);
      m.artifacts.splice(i, 1);
      m.counts.artifacts--;
      l.counts.import.artifacts--;
      l.id_map = l.id_map.filter(e => !e.legacy_id.endsWith(":review_md"));
    },
  ]) rewrite(change);
});

test("rehashing a text blob with a credential cannot pass independent verification", t => {
  const { rewrite, out } = bundle(t, agentExport);
  const result = rewrite((p, m, l) => {
    const a = p.artifacts.find(a => a.kind === "verify_log");
    const blob = m.blobs.find(b => b.storage_key === a.storage_key);
    fs.unlinkSync(path.join(out, blob.path));
    const bytes = Buffer.from("Authorization: Bearer TEST_FAKE_SECRET_X");
    const sha256 = sha256Prefixed(bytes);
    const storage_key = storageKeyForSha256Hex(sha256.slice(7));
    l.counts.import.artifact_bytes = m.counts.total_bytes += bytes.length - blob.size_bytes;
    for (const item of [a, m.artifacts.find(b => b.id === a.id), blob]) Object.assign(item, {storage_key, sha256, size_bytes: bytes.length});
    blob.path = `artifacts/${storage_key}`;
    fs.mkdirSync(path.dirname(path.join(out, blob.path)), {recursive: true});
    fs.writeFileSync(path.join(out, blob.path), bytes);
  });
  assert.ok(result.errors.some(e => e.code === "secret_detected"));
});

test("failed verification never echoes untrusted report fields or filenames", t => {
  const { rewrite, out } = bundle(t, redlineExport);
  const marker = "atr_pat_TEST_FAKE_CREDENTIAL";
  rewrite((p, m, l) => l.redactions.total = marker);
  fs.symlinkSync(out, path.join(out, "artifacts", marker), "dir");
  const result = runCli(["verify", "--dir", out, "--json"]);
  assert.equal(result.status, 1);
  assert.ok(!result.stdout.includes(marker));
});

test("writer preserves sibling files and refuses symlink ancestors; verify rejects unexpected root entries", t => {
  const { root, out, converted } = bundle(t, agentExport);
  const target = path.join(root, "target");
  const sibling = `${target}.tmp-legacy-import`;
  fs.mkdirSync(sibling);
  fs.writeFileSync(path.join(sibling, "keep"), "keep");
  assert.ok(writeOutputs(target, converted).ok);
  assert.ok(fs.existsSync(path.join(sibling, "keep")));
  const alias = path.join(root, "alias");
  fs.symlinkSync(root, alias, "dir");
  assert.equal(writeOutputs(path.join(alias, "outside"), converted).ok, false);
  assert.equal(verifyDirectory(path.join(alias, "bundle")).ok, false);
  fs.writeFileSync(path.join(out, "extra"), "extra");
  assert.equal(verifyDirectory(out).ok, false);
});

test("source conversion rejects cross-project references, dependency cycles and disguised binary evidence", t => {
  const { root } = bundle(t, agentExport);
  const inputPath = path.join(root, "export.json");
  const artifactRoot = path.join(fixtures, "artifacts");
  for (const change of [
    raw => raw.artifacts[1].project_id = "proj-archive",
    raw => raw.artifacts[1].task_id = "task-audit",
    raw => raw.tasks[1].depends_on_task_ids = ["task-child-2"],
    raw => raw.knowledge_documents[0].citations = [{kind: "task", reference: "task-archived"}],
    raw => raw.artifacts[1].mime = "image/png",
  ]) {
    const raw = JSON.parse(fs.readFileSync(agentExport));
    change(raw);
    fs.writeFileSync(inputPath, JSON.stringify(raw));
    assert.equal(convertInput({inputPath, artifactRoot}).ok, false, change.toString());
  }
});

test("unsafe input ancestors, source overlap, linked artifacts and empty artifact roots", t => {
  const { root, out, converted } = bundle(t, agentExport);
  assert.equal(runCli(["verify", "--dir", out, "--user-map", userMap]).status, 2);
  const source = path.join(root, "source");
  fs.mkdirSync(source);
  fs.writeFileSync(path.join(source, "export.json"), JSON.stringify({
    schema: "atrium.legacy.agentatrium.export.v1", exported_at: "2026-10-12T12:00:00Z",
  }));
  const alias = path.join(root, "alias");
  fs.symlinkSync(source, alias, "dir");
  assert.equal(convertInput({ inputPath: path.join(alias, "export.json") }).ok, false);
  const empty = convertInput({ inputPath: source });
  assert.equal(writeOutputs(path.join(source, "output"), empty).ok, false);
  assert.deepEqual(fs.readdirSync(source), ["export.json"]);
  const emptyBundle = path.join(root, "empty");
  assert.ok(writeOutputs(emptyBundle, empty).ok);
  assert.ok(verifyDirectory(emptyBundle).ok);
  fs.rmdirSync(path.join(emptyBundle, "artifacts"));
  fs.symlinkSync(source, path.join(emptyBundle, "artifacts"), "dir");
  assert.equal(verifyDirectory(emptyBundle).ok, false);
  const file = path.join(out, converted.manifest.blobs[0].path);
  fs.linkSync(file, path.join(root, "elsewhere"));
  assert.equal(verifyDirectory(out).ok, false);
});

test("credentials in nested JSON and environment assignments are removed before staging", t => {
  const { root } = bundle(t, agentExport);
  const inputPath = path.join(root, "export.json");
  const raw = JSON.parse(fs.readFileSync(agentExport));
  const fake = "TEST_FAKE_NEW_VALUE";
  raw.run_events[0].payload.extra = { token: fake, session_token: fake };
  raw.tasks[0].description = `SMTP_PASSWORD = \"${fake} with spaces\"`;
  fs.writeFileSync(inputPath, JSON.stringify(raw));
  const result = convertInput({ inputPath, artifactRoot: path.join(fixtures, "artifacts") });
  assert.equal(result.ok, true);
  assert.deepEqual(result.payload.run_events[0].payload.extra, {});
  assert.ok(!result.payloadText.includes(fake));
  raw.tasks[0].id = "atr_pat_TEST_FAKE_NEW_VALUE";
  raw.tasks[0].status = "invalid";
  raw.tasks[0].extra = "unsupported";
  fs.writeFileSync(inputPath, JSON.stringify(raw));
  const failure = runCli(["plan", "--input", inputPath, "--json"]);
  assert.equal(failure.status, 1);
  assert.ok(!failure.stdout.includes(fake));
});

test("reject untrusted policy, unknown record fields, duplicate JSON keys and inconsistent manifests", t => {
  const { rewrite, out, converted } = bundle(t, agentExport);
  rewrite(p => p.policy.memberships = "grant_admin");
  rewrite(p => p.tasks[0].worker_token = { nested: true });
  rewrite(p => p.tasks[0].auto_queue = true);
  rewrite((p, m) => m.artifacts[0].run_id = p.runs[0].id);
  rewrite((p, m) => m.blobs[0].path = "../outside");
  rewrite((p, m) => m.blobs[0] = m.blobs[1]);
  rewrite((p, m, l) => l.counts.import.artifact_blobs++);
  const payload = converted.payloadText.replace('{\n', '{\n  "tasks": [], \n');
  const plan = JSON.parse(converted.planText);
  plan.outputs.payload_sha256 = sha256Prefixed(payload);
  fs.writeFileSync(path.join(out, OUTPUT_FILES.payload), payload);
  fs.writeFileSync(path.join(out, OUTPUT_FILES.plan), stableJson(plan));
  const result = verifyDirectory(out);
  assert.ok(result.errors.some(e => e.code === "noncanonical_json"));
});

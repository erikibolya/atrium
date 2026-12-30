import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { parseUserMap } from "../lib/context.mjs";
import { buildOutputs, convertRaw, writeOutputs } from "../lib/transform.mjs";
import { verifyDirectory } from "../lib/verify.mjs";
import { sha256Prefixed } from "../lib/util.mjs";

function scratch(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "agent-history-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  return root;
}

const source = {
  schema: "atrium.legacy.agentatrium.export.v1",
  exported_at: "2026-01-01T00:00:00Z",
  projects: [{ id: "p", name: "Synthetic" }],
};
const task = status => ({ id: status.trim().toLowerCase(), project_id: "p", title: "Test", status });

test("AgentAtrium preserves canonical task history without queuing live work", () => {
  const tasks = ["Backlog", " READY ", "Running", "Review", "Blocked", "Done", "Cancelled"].map(task);
  const bundle = buildOutputs(convertRaw({ ...source, tasks }));
  assert.equal(bundle.ok, true);
  assert.equal(bundle.payload.tasks.length, tasks.length);
  for (const t of bundle.payload.tasks) {
    assert.equal(t.legacy_status, t.legacy_id);
    assert.equal(t.status, ["ready", "running"].includes(t.legacy_id) ? "backlog" : t.legacy_id);
  }
});

test("v1 tasks may omit legacy_status, but present values must match the projection", context => {
  const converted = convertRaw({ ...source, tasks: [task("Ready")] });
  const [t] = converted.payload.tasks;
  delete t.legacy_status;
  const previous = buildOutputs(converted);
  const out = path.join(scratch(context), "approved");
  assert.ok(writeOutputs(out, previous).ok);
  const verified = verifyDirectory(out);
  assert.ok(verified.verified);
  assert.equal(verified.hashes.plan_sha256, sha256Prefixed(previous.planBytes));
  for (const value of ["done", "unknown", "Ready", null, 1, ["ready"]]) {
    t.legacy_status = value;
    assert.equal(buildOutputs(converted).ok, false, JSON.stringify(value));
  }
  t.legacy_status = "ready";
  t.status = "ready";
  assert.equal(buildOutputs(converted).ok, false);
});

test("write reports a scoped mapping error before publishing any bundle", t => {
  const root = scratch(t);
  const input = path.join(root, "export.json");
  const map = path.join(root, "map.json");
  const out = path.join(root, "bundle");
  const account_id = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";
  const accounts = [{ id: "synthetic-one" }, { id: "synthetic-two" }];
  fs.writeFileSync(input, JSON.stringify({ ...source, accounts,
    memberships: accounts.map(a => ({ project_id: "p", account_id: a.id, role: "member" })) }));
  fs.writeFileSync(map, JSON.stringify({ accounts: accounts.map(a => ({ legacy_id: a.id, account_id })) }));
  const command = spawnSync(process.execPath, [path.join(import.meta.dirname, "../cli.mjs"),
    "write", "--input", input, "--user-map", map, "--out", out], { encoding: "utf8" });
  assert.equal(command.status, 1);
  assert.match(command.stderr, /ambiguous_account_mapping.*\/accounts\/1/);
  assert.ok(!command.stderr.includes(account_id) && !command.stderr.includes("synthetic-"));
  assert.equal(fs.existsSync(out), false);
});

test("reject actual account collisions before generating a plan, including email fallback", () => {
  const account_id = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";
  const accounts = [{ id: "first" }, { id: "second", email: "Example@example.test" }];
  const userMap = parseUserMap({ accounts: [
    { legacy_id: "first", account_id },
    { email: "example@example.test", account_id },
  ] });
  assert.deepEqual(userMap.errors, []);
  const result = convertRaw({ ...source, accounts }, { userMap });
  assert.equal(result.ok, false);
  assert.equal(result.payload, undefined);
  assert.deepEqual(result.errors, [{
    code: "ambiguous_account_mapping", path: "/accounts/1",
    message: "Multiple legacy accounts map to one target account. Review the user map.",
  }]);

  // An unused alias (e.g. another source) must not invalidate this bundle.
  const single = convertRaw({ ...source, accounts: accounts.slice(0, 1) }, { userMap });
  assert.equal(buildOutputs(single).ok, true);
  const distinct = parseUserMap({ accounts: [
    { legacy_id: "first", account_id },
    { legacy_id: "second", account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02" },
  ] });
  const converted = convertRaw({ ...source, accounts }, { userMap: distinct });
  assert.equal(buildOutputs(converted).ok, true);
  converted.payload.accounts[1].mapped_account_id = account_id;
  assert.equal(buildOutputs(converted).ok, false);
});

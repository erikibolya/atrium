import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";

function write(t, data, error) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "legacy-relations-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const input = path.join(dir, "export.json");
  const out = path.join(dir, "bundle");
  fs.writeFileSync(input, JSON.stringify({
    schema: "atrium.legacy.agentatrium.export.v1", exported_at: "2026-01-01T00:00:00Z",
    projects: [{ id: "p", name: "Demo" }], ...data,
  }));
  const result = spawnSync(process.execPath, [
    path.join(import.meta.dirname, "../cli.mjs"), "write", "--json", "--input", input,
    "--out", out, "--user-map", path.join(import.meta.dirname, "../fixtures/user-map.json"),
  ], { encoding: "utf8" });
  const report = JSON.parse(result.stdout);
  assert.equal(result.status, error ? 1 : 0, JSON.stringify(report.errors));
  if (error) {
    assert.ok(report.errors.some(e => e.code === error.code && e.path === error.path), JSON.stringify(report.errors));
    assert.equal(fs.existsSync(out), false);
    return;
  }
  return JSON.parse(fs.readFileSync(path.join(out, "import-payload.json"), "utf8"));
}

test("mapped owner outranks viewer only in the owned project", t => {
  const account_id = "acct-erik";
  const payload = write(t, {
    accounts: [{ id: account_id, global_role: "User" }],
    projects: [{ id: "p", name: "Owned", owner_account_id: account_id }, { id: "q", name: "Other" }],
    memberships: ["p", "q"].map(project_id => ({ project_id, account_id, role: "viewer" })),
  });
  assert.equal(payload.accounts[0].legacy_global_role, "member");
  assert.equal(payload.memberships.length, 2);
  assert.deepEqual(Object.fromEntries(payload.memberships.map(m => [m.legacy_project_id, m.role])),
    { p: "manager", q: "viewer" });
});

const study = decisions => ({
  design_studies: [{ id: "s", project_id: "p", title: "Study", variants: [{ id: "v", name: "A" }], decisions }],
});

test("explicit brief approval rejects a variant reference", t => {
  for (const decision of ["ApproveBrief", "approve_brief"]) {
    write(t, study([{ id: "d", decision, variant_id: "v" }]),
      { code: "invalid_variant_reference", path: "/design_studies/0/decisions/0/variant_id" });
  }
});

test("generic approval resolves the variant while brief approval stays study-level", t => {
  const [s] = write(t, study([
    { id: "a", decision: "Approve", variant_id: "v" },
    { id: "b", decision: "ApproveBrief", variant_id: null },
  ])).design_studies;
  const variant = s.decisions.find(d => d.legacy_id === "a");
  assert.equal(variant.decision, "approve_variant");
  assert.equal(variant.variant_id, s.variants[0].id);
  const brief = s.decisions.find(d => d.legacy_id === "b");
  assert.equal(brief.decision, "approve_brief");
  assert.ok(!("variant_id" in brief));
});

test("duplicate role IDs fail in either order before resolving task and knowledge roles", t => {
  for (const names of [["Programmer", "Reviewer"], ["Reviewer", "Programmer"]]) {
    write(t, {
      roles: names.map(name => ({ id: "r", name })),
      tasks: [{ id: "t", project_id: "p", title: "Task", status: "Done", role_id: "r" }],
      knowledge_documents: [{ id: "k", project_id: "p", scope: "role", role_id: "r", title: "Title", body: "Body" }],
    }, { code: "duplicate_legacy_id", path: "/roles/1/id" });
  }
});

for (const offset of ["+01:60", "-24:00"]) {
  test(`run start rejects invalid UTC offset ${offset}`, t => {
    write(t, {
      tasks: [{ id: "t", project_id: "p", title: "Task", status: "Done" }],
      runs: [{ id: "r", task_id: "t", status: "Succeeded", started_at: `2026-01-01T00:00:00${offset}` }],
    }, { code: "invalid_timestamp", path: "/runs/0/started_at" });
  });
}

import test from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { stableJson } from "../lib/util.mjs";

const base = () => ({
  schema: "atrium.legacy.agentatrium.export.v1", exported_at: "2026-01-01T00:00:00Z",
  projects: [{ id: "p", name: "Demo" }],
});

function fixture(t, raw) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "legacy-audit-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const input = path.join(dir, "export.json");
  const out = path.join(dir, "out");
  fs.writeFileSync(input, JSON.stringify(raw));
  const file = name => path.join(out, `import-${name}.json`);
  const read = name => JSON.parse(fs.readFileSync(file(name), "utf8"));
  function cli(status, ...args) {
    const result = spawnSync(process.execPath, [path.join(import.meta.dirname, "../cli.mjs"), ...args, "--json"],
      { encoding: "utf8" });
    assert.ok(!`${result.stdout}${result.stderr}`.includes("PRIVATE_CANARY"));
    const report = JSON.parse(result.stdout);
    assert.equal(result.status, status, JSON.stringify(report.errors));
    assert.equal(report.ok, status === 0);
    return report;
  }
  return { cli, input, out, file, read };
}

test("plan audits only the citation overflow count and preserves the first 16 in order", t => {
  const citations = Array.from({ length: 16 }, (_, i) => ({ kind: "project", reference: "p", label: `ref-${i}` }));
  const doc = { id: "doc", project_id: "p", scope: "project", title: "Title", body: "Body", citations };
  const extra = { kind: "url", reference: "https://example.test/PRIVATE_CANARY", label: "PRIVATE_CANARY" };
  const { cli, input, out, read } = fixture(t, { ...base(), knowledge_documents: [
    doc, { ...doc, id: "overflow", citations: [...citations, extra, extra] },
  ] });
  const { ok, ...plan } = cli(0, "plan", "--input", input);
  assert.deepEqual(plan.warnings.filter(w => w.code === "knowledge_citations_truncated"), [{
    code: "knowledge_citations_truncated", entity: "knowledge_document", legacy_id: "overflow",
    path: "/knowledge_documents/1/citations", detail: "omitted=2",
  }]);
  cli(0, "write", "--input", input, "--out", out);
  assert.deepEqual(read("plan"), plan);
  const payload = read("payload");
  assert.ok(!JSON.stringify(payload).includes("PRIVATE_CANARY"));
  assert.equal(payload.knowledge_documents.length, 2);
  for (const d of payload.knowledge_documents) {
    assert.deepEqual(d.citations.map(c => c.label), citations.map(c => c.label));
  }
  cli(0, "verify", "--dir", out, "--input", input);
});

for (const rawCount of [1, 2, 3, 4]) {
  test(`offline verify bounds source memberships by outcomes and owners: ${rawCount}`, t => {
    const member = { project_id: "p", account_id: "acct-erik", role: "member" };
    const { cli, input, out, read, file } = fixture(t, {
      ...base(), projects: [{ id: "p", name: "Demo", owner_account_id: "acct-erik" }],
      accounts: [{ id: "acct-erik" }, { id: "other" }],
      memberships: [member, member, { ...member, account_id: "other" }],
    });
    cli(0, "write", "--input", input, "--out", out, "--user-map", path.join(import.meta.dirname, "../fixtures/user-map.json"));
    const plan = read("plan");
    assert.deepEqual(plan.counts.import.memberships, { mapped: 1, skipped: 1 });
    assert.equal(plan.warnings.filter(w => w.code === "duplicate_membership_merged").length, 1);
    plan.counts.source.memberships = rawCount;
    fs.writeFileSync(file("plan"), stableJson(plan));
    const valid = rawCount === 2 || rawCount === 3;
    const report = cli(valid ? 0 : 1, "verify", "--dir", out);
    if (!valid) assert.ok(report.errors.some(e => e.code === "count_mismatch" && e.path === "/counts/source/memberships"));
  });
}

test("v1 normalizes offsets to UTC and truncates sub-millisecond digits without rounding", t => {
  const { cli, input, out, read } = fixture(t, {
    ...base(), exported_at: "2026-01-01T00:59:59.999999+01:00",
    projects: [{ id: "p", name: "Demo", created_at: "2026-01-01T23:15:00.000999999-02:00" }],
  });
  cli(0, "write", "--input", input, "--out", out);
  assert.equal(read("plan").source_exported_at, "2025-12-31T23:59:59.999Z");
  assert.equal(read("payload").projects[0].legacy_created_at, "2026-01-02T01:15:00.000Z");
  cli(0, "verify", "--dir", out, "--input", input);
});

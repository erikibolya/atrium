import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { screenshot } from "../helpers/png.mjs";
import { verifyDirectory } from "../../lib/verify.mjs";

const hash = data => `sha256:${createHash("sha256").update(data).digest("hex")}`;
const tools = path.resolve(import.meta.dirname, "../..");

function session(root) {
  const dir = path.join(root, "sessions", "capture");
  fs.mkdirSync(dir, { recursive: true });
  const png = screenshot(16, 16);
  const stamp = "2026-10-01T10:00:00Z";
  fs.writeFileSync(path.join(dir, "screenshot.png"), png);
  fs.writeFileSync(path.join(root, "project.json"), JSON.stringify({
    project: { id: "p", name: "Visual", slug: "visual" }, exported_at: stamp,
  }));
  fs.writeFileSync(path.join(dir, "meta.json"), JSON.stringify({
    id: "capture", project_id: "p", title: "Checkout", url: "https://example.test/?token=FAKE_URL",
    status: "submitted", created_by: "redline-user-erik",
    created_at: "2026-10-01T09:10:00Z", submitted_at: "2026-10-01T09:45:00Z",
    image: "screenshot.png", image_width: 16, image_height: 16, sha256: hash(png), size_bytes: png.length,
  }));
  fs.writeFileSync(path.join(dir, "annotations.json"), JSON.stringify({
    session: "capture", annotations: [{ type: "text", x: 2, y: 3, text: "Move token=FAKE_NOTE" }],
  }));
  fs.writeFileSync(path.join(dir, "review.md"), "Check\nAuthorization: Bearer FAKE_REVIEW");
  fs.writeFileSync(path.join(dir, "AI-PROMPT.md"), "SMTP_PASSWORD=FAKE_CREDENTIAL");
}

export function prepare(tmp, bin, socket, pg) {
  const root = path.join(tmp, "input");
  const log = "verified token=FAKE_LOG";
  session(path.join(root, "redline"));
  fs.mkdirSync(path.join(root, "agentatrium"));
  fs.writeFileSync(path.join(root, "agentatrium/verify.log"), log);
  const connection = ["-h", socket, "-p", "5432", "-U", "fixture", "-d", "postgres"];
  pg("psql", [...connection, "-Xwq", "-v", "ON_ERROR_STOP=1", "-v", `bytes=${log.length}`,
    "-v", `digest=${hash(log)}`, "-f", path.join(import.meta.dirname, "legacy.sql")]);
  function snapshot() {
    const dump = pg("pg_dump", [...connection, "--schema=agentatrium", "--restrict-key=FixtureOnly"]);
    return [hash(dump), ...fs.readdirSync(root, { recursive: true }).sort().map(name => {
      const file = path.join(root, name);
      const stat = fs.lstatSync(file);
      return [name, stat.mtimeMs, stat.mode, stat.isFile() && hash(fs.readFileSync(file))];
    })];
  }
  const before = snapshot();
  for (const system of ["agentatrium", "redline"]) {
    const out = path.join(tmp, system);
    const result = spawnSync(process.execPath, [path.join(tools, "source/cli.mjs"), "write", system,
      "--root", path.join(root, system), "--user-map", path.join(tools, "fixtures/user-map.json"), "--out", out], {
      env: { LEGACY_PSQL: path.join(bin, "psql"), LEGACY_PG_SOCKET: socket,
        LEGACY_PG_DATABASE: "postgres", LEGACY_PG_USER: "reader" },
      timeout: 30000, encoding: "utf8",
    });
    assert.ok(!/FAKE_/.test(result.stdout + result.stderr));
    assert.equal(result.status, 0, `${system}: ${result.stderr}`);
    const report = JSON.parse(result.stdout);
    assert.ok(report.verified && report.redactions.total > 0);
    const checked = verifyDirectory(out);
    assert.ok(checked.verified);
    assert.deepEqual(checked.hashes, report.hashes);
    assert.deepEqual(checked.counts, report.counts.import);
    if (system === "agentatrium") {
      const text = fs.readFileSync(path.join(out, "import-payload.json"), "utf8");
      const payload = JSON.parse(text);
      assert.equal(payload.projects[0].legacy_owner_account_id, "acct-martina");
      assert.equal(payload.memberships.find(m => m.legacy_account_id === "acct-martina")?.role, "manager");
      const labels = payload.run_events[0].payload.labels;
      assert.deepEqual(labels, {2:"second", 10:"tenth", ["__proto__"]:"original", "🚀":"launch", "\ue000":"private-use"});
      assert.ok(text.indexOf('"10":') < text.indexOf('"2":'));
      assert.ok(text.indexOf('"\ue000":') < text.indexOf('"🚀":'));
    }
  }
  assert.deepEqual(snapshot(), before);
}

import test from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import { verifyDirectory } from "../lib/verify.mjs";
import { screenshot } from "./helpers/png.mjs";

const fixtures = path.resolve(import.meta.dirname, "../fixtures");
const cli = path.resolve(import.meta.dirname, "../source/cli.mjs");
const hash = data => `sha256:${createHash("sha256").update(data).digest("hex")}`;
const stamp = "2026-10-01T10:00:00Z";
const json = (file, value) => fs.writeFileSync(file, JSON.stringify(value));
const read = file => JSON.parse(fs.readFileSync(file));

function workspace(t) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "legacy-"));
  t.after(() => fs.rmSync(tmp, { recursive: true, force: true }));
  const root = path.join(tmp, "input");
  fs.mkdirSync(root);
  return { tmp, root, out: path.join(tmp, "output") };
}

function snapshot(root) {
  return fs.readdirSync(root, { recursive: true }).sort().map(name => {
    const file = path.join(root, name);
    const stat = fs.lstatSync(file);
    return [name, stat.mtimeMs, stat.mode, stat.isFile() ? hash(fs.readFileSync(file)) : null];
  });
}

function invoke(system, root, env, mode, out, fails = false) {
  const args = [cli, mode, system, "--root", root, "--user-map", path.join(fixtures, "user-map.json")];
  if (out) args.push("--out", out);
  const { status, stdout, stderr } = spawnSync(process.execPath, args, { env, encoding: "utf8", timeout: 30000 });
  assert.doesNotMatch(stdout + stderr, /FAKE|legacy-[/\w]+/);
  if (fails) {
    assert.equal(status, 1);
    assert.equal(stdout, "");
    assert.match(stderr, /^Source extraction or verification failed/);
    return;
  }
  assert.equal(status, 0, stderr);
  return JSON.parse(stdout);
}

function exercise(system, { root, out }, env = {}) {
  const before = snapshot(root);
  const dry = invoke(system, root, env, "dry-run");
  assert.equal(fs.existsSync(out), false);
  assert.ok(dry.redactions.total > 0);
  for (const mode of ["write", "verify"]) {
    const report = invoke(system, root, env, mode, out);
    assert.equal(report.verified, true);
    assert.deepEqual(report.hashes, dry.hashes);
    assert.deepEqual(report.counts, dry.counts);
  }
  const checked = verifyDirectory(out);
  assert.equal(checked.verified, true);
  assert.deepEqual(checked.hashes, dry.hashes);
  assert.deepEqual(checked.counts, dry.counts.import);
  const manifest = read(path.join(out, "artifact-manifest.json"));
  for (const blob of manifest.blobs) {
    const data = fs.readFileSync(path.join(out, blob.path));
    assert.equal(hash(data), blob.sha256);
    assert.equal(data.length, blob.size_bytes);
  }
  for (const name of fs.readdirSync(out, { recursive: true })) {
    const file = path.join(out, name);
    if (fs.statSync(file).isFile()) assert.doesNotMatch(fs.readFileSync(file, "utf8"), /FAKE|password_hash/);
  }
  fs.appendFileSync(path.join(out, manifest.blobs[0].path), "!");
  invoke(system, root, env, "verify", out, true);
  assert.deepEqual(snapshot(root), before);
  return { ...dry.counts, payload: read(path.join(out, "import-payload.json")) };
}

function sessions(t, png = screenshot(100, 100)) {
  const work = workspace(t);
  const dir = path.join(work.root, "sessions", "capture");
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, "screenshot.png"), png);
  json(path.join(work.root, "project.json"), { project: { id: "p", name: "Example" }, exported_at: stamp });
  json(path.join(dir, "meta.json"), {
    id: "capture", project_id: "p", title: "Checkout", url: "https://example.test/?token=FAKE_URL",
    status: "submitted", created_at: stamp, created_by: "redline-user-erik",
    image: "screenshot.png", image_width: 100, image_height: 100, sha256: hash(png), size_bytes: png.length,
  });
  json(path.join(dir, "annotations.json"), {
    session: "capture", annotations: [{ type: "text", x: 2, y: 3, text: "Move token=FAKE_NOTE" }],
  });
  fs.writeFileSync(path.join(dir, "review.md"), "Check\nAuthorization: Bearer FAKE_REVIEW");
  fs.writeFileSync(path.join(dir, "AI-PROMPT.md"), "SMTP_PASSWORD=FAKE_CREDENTIAL");
  return { ...work, dir };
}

test("Redline rejects rounded coordinates before staging", t => {
  const {root,dir,out} = sessions(t);
  const file = path.join(dir, "annotations.json");
  const original = fs.readFileSync(file, "utf8").replace('"x":2', '"x":2.0000000000000001');
  fs.writeFileSync(file, original);
  invoke("redline", root, {}, "write", out, true);
  assert.equal(fs.existsSync(out), false);
  assert.equal(fs.readFileSync(file, "utf8"), original);
});

test("historical malformed screenshot retains its exact bytes during source staging", t => {
  const sample = fs.readFileSync(path.join(fixtures, "artifacts/redline/session-image/screenshot.png"));
  const expected = "sha256:6fe16215eecc29012e918376652e6ee7dbecc307cdf245fa5bdb76855d912b94";
  assert.equal(hash(sample), expected);
  // Keep the historical 100×100 declaration. Bundle integrity does not imply decodability.
  const work = sessions(t, sample);
  const result = exercise("redline", work);
  assert.equal(result.payload.captures[0].media.sha256, expected);
});

test("Redline files → verified bundle with redacted notes, review and prompt", t => {
  const work = sessions(t);
  const result = exercise("redline", work);
  assert.deepEqual(result.source, { sessions: 1, annotations: 1, projects: 1, files: 1 });
  for (const key of ["tasks", "annotations", "captures", "rounds"]) assert.equal(result.import[key], 1);
  assert.equal(result.import.artifacts, 3);
  const media = result.payload.captures[0].media;
  assert.equal(media.sha256, hash(fs.readFileSync(path.join(work.dir, "screenshot.png"))));
  assert.deepEqual([media.width, media.height], [100, 100]);
  assert.match(result.payload.annotations[0].note, /Move .*REDACTED/);
});

test("replay rejects changed content even when the previous bundle still verifies", t => {
  const { root, out, dir } = sessions(t);
  invoke("redline", root, {}, "write", out);
  fs.writeFileSync(path.join(dir, "review.md"), "Updated review");
  assert.equal(verifyDirectory(out).verified, true);
  invoke("redline", root, {}, "verify", out, true);
});

test("Redline rejects escapes, links, unsupported files, oversized input and hash drift", t => {
  const { root, tmp, dir, out } = sessions(t);
  const reject = () => invoke("redline", root, {}, "write", out, true);
  invoke("redline", root, {}, "write", path.join(root, "nested"), true);
  assert.equal(fs.existsSync(path.join(root, "nested")), false);
  const meta = path.join(dir, "meta.json");
  const valid = read(meta);
  for (const diff of [{ image: "../outside" }, { project_id: "other" }, { sha256: hash("wrong") }]) {
    json(meta, { ...valid, ...diff });
    reject();
  }
  json(meta, valid);
  const other = path.join(tmp, "outside");
  fs.linkSync(meta, other);
  reject();
  fs.unlinkSync(other);
  const unexpected = path.join(dir, "FAKE.zip");
  fs.writeFileSync(unexpected, "");
  reject();
  fs.unlinkSync(unexpected);
  fs.renameSync(meta, other);
  fs.symlinkSync(other, meta);
  reject();
  fs.unlinkSync(meta);
  fs.renameSync(other, meta);
  fs.truncateSync(meta, 524289);
  reject();
  assert.equal(fs.existsSync(out), false);
});

// Executable schema contract. Only the test process runs DDL, in its own cluster.
const fixture = `
CREATE SCHEMA agentatrium;
SET search_path = agentatrium;
CREATE TABLE snapshot(exported_at timestamptz);
CREATE TABLE accounts(id text PRIMARY KEY,email text,display_name text,global_role text,password_hash text);
CREATE TABLE roles(id text PRIMARY KEY,name text);
CREATE TABLE projects(id text PRIMARY KEY,name text,slug text,description text,default_branch text,status text,owner_account_id text,created_at timestamptz);
CREATE TABLE memberships(id text PRIMARY KEY,project_id text,account_id text,role text,can_review boolean);
CREATE TABLE tasks(id text PRIMARY KEY,project_id text,parent_task_id text,title text,description text,acceptance_criteria text,status text,kind text,priority int,role_id text,budget_usd numeric,depends_on_task_ids text[],created_at timestamptz);
CREATE TABLE runs(id text PRIMARY KEY,task_id text,status text,attempt int,summary text,verify_stdout text,started_at timestamptz,ended_at timestamptz,cost_usd numeric,tokens int);
CREATE TABLE run_events(id text PRIMARY KEY,run_id text,type text,payload jsonb,created_at timestamptz);
CREATE TABLE knowledge_documents(id text PRIMARY KEY,project_id text,scope text,role_id text,title text,body text,status text,created_at timestamptz);
CREATE TABLE design_studies(id text PRIMARY KEY,project_id text,task_id text,title text,brief text,status text,variants jsonb,decisions jsonb);
CREATE TABLE artifacts(id text PRIMARY KEY,project_id text,task_id text,run_id text,kind text,mime text,path text,size_bytes int,sha256 text);
INSERT INTO snapshot VALUES ('${stamp}');
INSERT INTO accounts VALUES ('acct-erik','erik@example.test','Example','User','FAKE_HASH');
INSERT INTO projects VALUES ('p','Example','example','Demo','dev','Active',null,'${stamp}');
INSERT INTO memberships VALUES ('m','p','acct-erik','developer',true);
INSERT INTO roles VALUES ('r','Programmer');
INSERT INTO tasks VALUES ('t','p',null,'Update','token=FAKE_TASK','Test','Done','Implementation',1,'r',12.5,'{}','${stamp}');
INSERT INTO runs VALUES ('run','t','Succeeded',1,'Done','Authorization: Bearer FAKE_RUN','${stamp}','${stamp}',1.25,123);
INSERT INTO run_events VALUES ('e','run','run.log','{"message":"ok","authorization":"FAKE_KEY","labels":{"2":"second","10":"tenth","__proto__":"original","🚀":"launch","\\ue000":"private-use"}}','${stamp}');
INSERT INTO knowledge_documents VALUES ('k','p','Project',null,'Guide','Use tests','Active','${stamp}');
INSERT INTO design_studies VALUES ('d','p',null,'Demo','Study','Draft','[]','[]');
CREATE ROLE reader LOGIN;
GRANT USAGE ON SCHEMA agentatrium TO reader;
GRANT SELECT ON ALL TABLES IN SCHEMA agentatrium TO reader;
REVOKE SELECT ON accounts FROM reader;
GRANT SELECT(id,email,display_name,global_role) ON accounts TO reader;
`;

const bin = process.env.LEGACY_TEST_PG17_BIN ??
  (process.env.ATRIUM_PG_DUMP === "/pg17/bin/pg_dump" ? "/pg17/bin" : null);

test("private socket-only PostgreSQL 17 → canonical bundle; unchanged data and schema", {
  skip: bin === null && "set LEGACY_TEST_PG17_BIN to run isolated PostgreSQL fixture",
}, t => {
  assert.ok(path.isAbsolute(bin));
  const work = workspace(t);
  const { tmp, root } = work;
  const data = path.join(tmp, "data");
  const env = { HOME: tmp, LC_ALL: "C", ...(bin === "/pg17/bin" ? { LD_LIBRARY_PATH: "/pg17/lib" } : {}) };
  function run(tool, args, input) {
    const result = spawnSync(path.join(bin, tool), args, { input, env, timeout: 30000, encoding: "utf8" });
    assert.equal(result.status, 0, result.stderr);
    return result.stdout;
  }
  assert.match(run("postgres", ["--version"]), /PostgreSQL\) 17\./);
  run("initdb", ["-D", data, "-U", "fixture", "-E", "UTF8", "--auth-local=trust", "--auth-host=reject"]);
  fs.appendFileSync(path.join(data, "postgresql.conf"), "listen_addresses = ''\nunix_socket_directories = '.'\n");
  run("pg_ctl", ["-D", data, "-l", path.join(tmp, "server.log"), "-w", "start"]);
  try {
    const connection = ["-h", data, "-p", "5432", "-U", "fixture", "-d", "postgres"];
    const sql = input => run("psql", ["-XwqAt", "-v", "ON_ERROR_STOP=1", ...connection], input);
    const log = "verified token=FAKE_LOG";
    fs.writeFileSync(path.join(root, "verify.log"), log);
    sql(fixture + `INSERT INTO artifacts VALUES ('a','p','t','run','verify_log','text/plain','verify.log',${log.length},'${hash(log)}');`);
    const dump = () => hash(run("pg_dump", [...connection, "--schema=agentatrium", "--restrict-key=FixtureOnly"]));
    const before = dump();
    const rc = path.join(tmp, "psqlrc");
    fs.writeFileSync(rc, "\\quit\n");
    const config = {
      LEGACY_PSQL: path.join(bin, "psql"), LEGACY_PG_SOCKET: data, LEGACY_PG_DATABASE: "postgres",
      LEGACY_PG_USER: "reader", PSQLRC: rc, PGSERVICE: "invalid", PGOPTIONS: "-csearch_path=public",
    };
    const result = exercise("agentatrium", work, config);
    assert.equal(before, dump());
    for (const key of ["projects", "tasks", "runs", "run_events", "design_studies", "artifacts"]) {
      assert.equal(result.source[key], 1);
      assert.equal(result.import[key], 1);
    }
    assert.equal(result.import.memberships.mapped, 1);
    assert.equal(result.payload.knowledge_documents[0].status, "proposed");
    assert.equal(result.payload.tasks[0].budget_usd, 12.5);
    assert.equal(result.payload.runs[0].cost_usd, 1.25);
    const event = result.payload.run_events[0].payload;
    assert.deepEqual(event.labels, {2:"second", 10:"tenth", ["__proto__"]:"original", "🚀":"launch", "\ue000":"private-use"});
    const text = fs.readFileSync(path.join(work.out, "import-payload.json"), "utf8");
    assert.ok(text.indexOf('"10":') < text.indexOf('"2":'));
    assert.ok(text.indexOf('"\ue000":') < text.indexOf('"🚀":'));
    invoke("agentatrium", root, config, "write", path.join(data, "inside"), true);
    assert.equal(fs.existsSync(path.join(data, "inside")), false);
    invoke("agentatrium", root, { ...config, LEGACY_PG_DATABASE: "dbname=FAKE options=bad" }, "dry-run", null, true);
    sql(`UPDATE agentatrium.run_events SET payload='{"count":9007199254740993}'`);
    const precise = dump();
    invoke("agentatrium", root, config, "dry-run", null, true);
    assert.equal(dump(), precise);
    sql("UPDATE agentatrium.run_events SET payload='{}'; INSERT INTO agentatrium.roles SELECT 'extra-' || i, 'Programmer' FROM generate_series(1,1000) i;");
    invoke("agentatrium", root, config, "dry-run", null, true);
  } finally {
    run("pg_ctl", ["-D", data, "-m", "fast", "-w", "stop"]);
  }
});

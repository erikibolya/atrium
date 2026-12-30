import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { buildOutputs, convertInput, convertRaw, loadJsonFile, writeOutputs } from "../lib/transform.mjs";
import { verifyDirectory } from "../lib/verify.mjs";
import { sha256Prefixed, stableJson } from "../lib/util.mjs";

function scratch(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "legacy-fidelity-"));
  t.after(() => fs.rmSync(dir, {recursive:true, force:true}));
  return dir;
}
const stamp = "2026-10-01T10:00:00Z";
const base = (system = "agentatrium") => ({
  schema: `atrium.legacy.${system}.export.v1`, exported_at: stamp,
  projects: [{id:"p", name:"Demo"}],
});
const task = id => ({id, project_id:"p", title:id, status:"Done"});
const history = payload => ({
  ...base(), tasks:[task("t")], runs:[{id:"r", task_id:"t", status:"Succeeded"}],
  run_events:[{id:"e", run_id:"r", type:"run.log", payload}],
});
const convert = raw => buildOutputs(convertRaw(raw));

test("reject lossy JSON numbers before conversion, accept equivalent decimals and exponents", t => {
  const file = path.join(scratch(t), "input.json");
  for (const token of ["0.10", "-1.2300e+2", "1e-6", "0e+999", "9007199254740991",
    "9007199254740993", "9.007199254740993e15", "1.00000000000000001", "1e-999",
    "1e500", "-1234567890123456789e-20", "0.10000000000000001"]) {
    const text = `{"label":"9007199254740993","nested":[${token}]}`;
    fs.writeFileSync(file, text);
    assert.equal(loadJsonFile(file).ok, ["0.10","-1.2300e+2","1e-6","0e+999","9007199254740991"].includes(token), token);
    assert.equal(fs.readFileSync(file,"utf8"), text);
  }
});

test("JSON artifacts keep prototype keys and reject irreversible rounding", t => {
  const root = scratch(t);
  const file = path.join(root, "data.json");
  const raw = {...base(), artifacts:[{id:"a",project_id:"p",kind:"manifest",mime:"application/json",path:"data.json"}]};
  const read = () => buildOutputs(convertRaw(raw, {artifactRoot:root}));
  const original = '{"__proto__":{"label":"🚀","token":"FAKE"},"constructor":"test","2":1.5}';
  fs.writeFileSync(file, original);
  const result = read();
  assert.ok(result.ok, JSON.stringify(result.errors));
  assert.deepEqual(JSON.parse([...result.blobs.values()][0]), {["__proto__"]:{label:"🚀"},constructor:"test","2":1.5});
  assert.equal(fs.readFileSync(file,"utf8"), original);
  fs.writeFileSync(file, '{"value":1.00000000000000001}');
  assert.equal(read().ok, false);
});

test("event keys survive canonical UTF-8 ordering, redaction and replay", t => {
  const inputPath = path.join(scratch(t), "export.json");
  const payload = JSON.parse('{"2":"two","10":"ten","__proto__":{"ok":"🚀","token":"FAKE"},"constructor":"yes","prototype":3,"🚀":4,"\\ue000":5}');
  fs.writeFileSync(inputPath, JSON.stringify(history(payload)));
  const result = convertInput({inputPath});
  assert.ok(result.ok);
  const text = result.payloadText;
  assert.ok(text.indexOf('"10":') < text.indexOf('"2":'));
  assert.ok(text.indexOf('"\ue000":') < text.indexOf('"🚀":'));
  delete payload.__proto__.token;
  assert.deepEqual(JSON.parse(text).run_events[0].payload, payload);
  const out = `${inputPath}.bundle`;
  assert.ok(writeOutputs(out, result).ok);
  assert.ok(verifyDirectory(out, {inputPath}).verified);
});

test("previous v1 numeric key order verifies against source without rewriting approval", t => {
  const inputPath = path.join(scratch(t), "export.json");
  fs.writeFileSync(inputPath, JSON.stringify(history({"2":"two","10":"ten"})));
  const result = convertInput({inputPath});
  const out = `${inputPath}.bundle`;
  assert.ok(writeOutputs(out, result).ok);
  const previous = JSON.stringify(JSON.parse(result.payloadText), null, 2) + "\n";
  result.plan.outputs.payload_sha256 = sha256Prefixed(previous);
  const plan = stableJson(result.plan);
  fs.writeFileSync(path.join(out,"import-payload.json"), previous);
  fs.writeFileSync(path.join(out,"import-plan.json"), plan);
  const verified = verifyDirectory(out, {inputPath});
  assert.ok(verified.verified);
  assert.equal(verified.hashes.plan_sha256, sha256Prefixed(plan));
  assert.equal(fs.readFileSync(path.join(out,"import-plan.json"),"utf8"), plan);
  fs.writeFileSync(inputPath, JSON.stringify(history({"2":"changed","10":"ten"})));
  assert.equal(verifyDirectory(out, {inputPath}).verified, false);
});

test("event text truncation keeps complete Unicode scalars and distinct field names", () => {
  const payload = {"bad field":"one",field_0:"two",value:"a".repeat(3999) + "🚀!"};
  const result = convert(history(payload));
  assert.ok(result.ok);
  const event = JSON.parse(result.payloadText).run_events[0].payload;
  assert.equal(event.value, "a".repeat(3999) + "🚀");
  assert.equal(event.field_0, "two");
  assert.ok(Object.values(event).includes("one"));
});

test("combined parent and prerequisite graph matches server validation", () => {
  const parent = task("parent"), child = {...task("child"), parent_task_id:"parent"};
  assert.ok(convert({...base(), tasks:[parent,child]}).ok);
  assert.equal(convert({...base(), tasks:[{...parent,depends_on_task_ids:["child"]},child]}).ok, false);
  assert.equal(convert({...base(), tasks:[parent,{...child,depends_on_task_ids:["parent"]}]}).ok, false);
});

test("count Redline source annotations even without capture media", () => {
  const session = {id:"s", project_id:"p", meta:{created_at:stamp}, files:[],
    annotations:{session:"s",annotations:[{type:"text",text:"hello",x:1,y:2}]}};
  const result = convert({...base("redline"),sessions:[session]});
  assert.ok(result.ok);
  assert.equal(result.counts.source.annotations, 1);
  assert.equal(result.counts.import.annotations, 0);
  assert.ok(result.warnings.some(w => w.code === "capture_media_missing"));
  session.annotations.annotations = [];
  const empty = convert({...base("redline"),sessions:[session]});
  assert.ok(empty.warnings.some(w => w.code === "capture_media_missing"));
});

for (const system of ["agentatrium","redline"]) {
  test(`${system}: colliding slugs remain unique and deterministic`, () => {
    const raw = {...base(system), projects:Array.from({length:8}, (_,i) => ({id:`p${i}`,name:"Demo"}))};
    if (system === "redline") raw.sessions = [];
    const result = convert(raw);
    assert.ok(result.ok, JSON.stringify(result.errors));
    assert.equal(new Set(result.payload.projects.map(p=>p.slug)).size, 8);
    assert.equal(result.planText, convert(raw).planText);
  });
}

test("failed publish leaves an existing empty destination intact", t => {
  const root = scratch(t);
  const out = path.join(root,"out");
  fs.mkdirSync(out);
  const before = fs.statSync(out);
  t.mock.method(fs,"renameSync", () => { throw new Error("simulated failure"); });
  assert.equal(writeOutputs(out, convert(base())).ok, false);
  assert.deepEqual(fs.readdirSync(root), ["out"]);
  assert.equal(fs.statSync(out).ino, before.ino);
});

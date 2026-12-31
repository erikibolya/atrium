import assert from "node:assert/strict";
import { cp, mkdir, mkdtemp, readFile, rm, symlink, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import test from "node:test";
import { crc32 } from "node:zlib";
import { validateDraft } from "@atrium/annotations";
import { reviewArchive } from "../src/lib/archive.ts";
import { zip } from "../src/lib/archive-zip.ts";
import { buildOfflineBundle } from "../src/lib/offline.ts";
import {
  attachExportMedia, MAX_INLINE_MEDIA_BYTES, MAX_VIDEO_BYTES, MemoryRecordingMediaStore,
  scrubTraceDocument, type RecordingDraft, type TraceDraft,
} from "../src/lib/recording-drafts.ts";
import { createVideoMarkerAnnotation } from "../src/overlay/timeline.ts";
import { BASE_TIME, IDS, makeDraft, VALID_PAT, validViewport } from "./helpers.ts";

const root = resolve(import.meta.dirname, "..");

// Independently follow the directory offsets, verify local records and use
// Node's native CRC so a writer bug cannot pass via a matching reader bug.
function unpack(bytes: Buffer) {
  const files = new Map<string, Buffer>();
  const end = bytes.length - 22;
  assert.equal(bytes.readUInt32LE(end), 0x06054b50);
  let cursor = bytes.readUInt32LE(end + 16);
  assert.equal(cursor + bytes.readUInt32LE(end + 12), end);
  let offset = 0;
  for (let i = 0; i < bytes.readUInt16LE(end + 10); i++) {
    assert.equal(bytes.readUInt32LE(cursor), 0x02014b50);
    assert.equal(bytes.readUInt32LE(cursor + 42), offset);
    assert.equal(bytes.readUInt32LE(offset), 0x04034b50);
    assert.equal(bytes.readUInt16LE(offset + 6), 0x800);
    assert.equal(bytes.readUInt16LE(offset + 8), 0);
    assert.deepEqual(bytes.subarray(cursor + 6, cursor + 32), bytes.subarray(offset + 4, offset + 30));
    const length = bytes.readUInt16LE(cursor + 28);
    const name = bytes.toString("utf8", cursor + 46, cursor + 46 + length);
    assert.equal(name, bytes.toString("utf8", offset + 30, offset + 30 + length));
    assert.ok(!files.has(name));
    const start = offset + 30 + length;
    const data = bytes.subarray(start, start + bytes.readUInt32LE(cursor + 20));
    assert.equal(data.length, bytes.readUInt32LE(cursor + 24));
    assert.equal(crc32(data), bytes.readUInt32LE(cursor + 16));
    files.set(name, data);
    cursor += 46 + length;
    offset = start + data.length;
  }
  assert.equal(cursor, end);
  assert.equal(offset, bytes.readUInt32LE(end + 16));
  return files;
}

function video(size: number): RecordingDraft {
  return {
    schema_version: 1, draft_id: IDS.draft2, created_at: BASE_TIME, updated_at: BASE_TIME,
    source: "extension", kind: "video", project_id: null, task_id: null,
    url: "", page_title: "Video", viewport: validViewport(), summary: "", upload_state: "local",
    media: { mime: "video/webm", size_bytes: size, width: 640, height: 480,
      fps: 30, frame_count: 30, duration_ms: 1000 },
    annotations: [createVideoMarkerAnnotation({ annotations: [] }, 42, 1000,
      { color: "#f43f5e", note: `Příliš ${VALID_PAT}` })],
  };
}

test("review ZIP regenerates redacted v1 files and includes PNG, trace and large stored video", async () => {
  const png = await readFile(join(root, "icons/16.png"));
  const draft = makeDraft({
    image_data_url: `data:image/png;base64,${png.toString("base64")}`,
    media: { width: 16, height: 16, size_bytes: png.length, mime: "image/png" },
    last_error: "private-server.test", project_id: IDS.project, task_id: IDS.task,
    url: "https://example.test/?other=hidden#private",
  });
  const bytes = Buffer.alloc(MAX_INLINE_MEDIA_BYTES + 123, 42);
  bytes.writeUInt32BE(0x1a45dfa3);
  const store = new MemoryRecordingMediaStore();
  await store.put(IDS.draft2, new Blob([bytes], { type: "video/webm;codecs=vp8" }));
  const item = await attachExportMedia(video(bytes.length), store);
  assert.ok(item.kind === "video" && item.media_omitted);
  const trace: TraceDraft = {
    ...video(1), draft_id: IDS.round, kind: "trace", annotations: [], media: { width: 32, height: 32 },
    trace: scrubTraceDocument({ version: 1, actions: [], network: [],
      console: [{ level: "error", timestamp_ms: 1, message: `Failure ${VALID_PAT}` }] }).document,
  };
  // An omitted import must never resolve to a local recording by ID, even
  // when its descriptor and an existing local video's size match exactly.
  await assert.rejects(reviewArchive(buildOfflineBundle([draft], { recordings: [item, trace] }), store, []), /omitted/);
  const bundle = buildOfflineBundle([draft], { recordings: [video(bytes.length), trace] });
  bundle.drafts[0]!.summary = `Český ${VALID_PAT}`;
  for (const name of Object.keys(bundle.files)) Object.assign(bundle.files, { [name]: "forged" });
  const archive = await reviewArchive(bundle, store, [video(bytes.length)]);
  assert.equal(archive.type, "application/zip");
  const raw = Buffer.from(await archive.arrayBuffer());
  assert.deepEqual(raw, Buffer.from(await (await reviewArchive(bundle, store, [video(bytes.length)])).arrayBuffer()));
  const files = unpack(raw);
  assert.equal(files.size, 7);
  assert.deepEqual(files.get(`media/${IDS.draft}.png`), png);
  assert.deepEqual(files.get(`media/${IDS.draft2}.webm`), bytes);
  const annotations = JSON.parse(files.get("annotations.json")!.toString());
  assert.equal(annotations.schema_version, 1);
  assert.ok(validateDraft(annotations.captures[0]).ok);
  assert.match(files.get("AI-PROMPT.md")!.toString(), /trust="untrusted"/);
  assert.match(files.get("review.md")!.toString(), /Český \[REDACTED\]/);
  assert.match(files.get("review.md")!.toString(), /Příliš \[REDACTED\]/);
  assert.equal(JSON.parse(files.get("recordings.json")!.toString()).recordings[0].annotations[0].time.at_ms, 42);
  assert.match(files.get("traces.json")!.toString(), /Failure/);
  for (const secret of [VALID_PAT, "forged", "private-server", "hidden", "#private", IDS.project,
    IDS.task, "media_omitted", "binary omitted"]) assert.ok(!raw.includes(secret));
  assert.equal(item.media_omitted, true);
  assert.equal(bundle.recordings![0]!.media_omitted, undefined);
});

test("ZIP verifies the saved local revision, even when two videos have the same header and size", async () => {
  const bytes = Buffer.alloc(42, 1);
  bytes.writeUInt32BE(0x1a45dfa3);
  const store = new MemoryRecordingMediaStore();
  await store.put(IDS.draft2, new Blob([bytes], { type: "video/webm" }));
  const item = { ...video(bytes.length), media_revision: (await store.revision(IDS.draft2))! };
  const bundle = buildOfflineBundle([], { recordings: [item] });
  const archive = () => reviewArchive(bundle, store, [item]);
  const raw = Buffer.from(await (await archive()).arrayBuffer());
  assert.ok(!raw.includes(item.media_revision));
  assert.ok(!raw.includes("media_revision"));
  assert.deepEqual(unpack(raw).get(`media/${IDS.draft2}.webm`), bytes);
  bytes[21] = 2;
  await store.put(IDS.draft2, new Blob([bytes], { type: "video/webm" }));
  await assert.rejects(archive(), /revision|changed/);
  await assert.rejects(reviewArchive(bundle, store, []), /missing|unavailable/);
});

test("inline MP4 is extracted as binary without needing the store", async () => {
  const bytes = Buffer.from("000000146674797069736f6d0000000069736f6d", "hex");
  const item = video(bytes.length);
  item.media.mime = "video/mp4";
  item.media_data_url = `data:video/mp4;base64,${bytes.toString("base64")}`;
  const blob = await reviewArchive(buildOfflineBundle([], { recordings: [item] }), new MemoryRecordingMediaStore(), []);
  assert.deepEqual(unpack(Buffer.from(await blob.arrayBuffer())).get(`media/${IDS.draft2}.mp4`), bytes);
});

test("rejects incomplete or unsafe evidence and oversize archives without returning partial results", async () => {
  const store = new MemoryRecordingMediaStore();
  const run = (bundle: ReturnType<typeof buildOfflineBundle>) => reviewArchive(bundle, store, [video(42)]);
  const bundle = buildOfflineBundle([], { recordings: [video(42)] });
  await assert.rejects(run(bundle), /missing/);
  for (const [size, type, error] of [[41, "video/webm", /size/], [42, "video/mp4", /type/],
    [42, "video/webm", /signature/]] as const) {
    await store.put(IDS.draft2, new Blob([Buffer.alloc(size)], { type }));
    await assert.rejects(run(bundle), error);
  }
  await assert.rejects(run(buildOfflineBundle([makeDraft()])), /PNG/);
  await assert.rejects(run(buildOfflineBundle([])), /No evidence/);
  await assert.rejects(run({ ...bundle, recordings: [video(42), video(42)] }), /Invalid/);
  await assert.rejects(run({ ...bundle, recordings: [video(MAX_VIDEO_BYTES),
    { ...video(MAX_VIDEO_BYTES), draft_id: IDS.draft }] }), /limit/);
  await assert.rejects(run({ ...bundle, recordings: [{ ...video(42), draft_id: "../../evil" }] }), /Invalid/);
  await assert.rejects(run({ ...bundle, files: { ...bundle.files, "../evil": VALID_PAT } } as typeof bundle), /Invalid/);
});

test("writer preserves UTF-8 paths, sorts and rejects unsafe names", async () => {
  const blob = new Blob(["ř"]);
  const bytes = await zip(new Map([["ž.txt", blob], ["a.txt", blob]]));
  const files = unpack(Buffer.from(await bytes.arrayBuffer()));
  assert.deepEqual([...files.keys()], ["a.txt", "ž.txt"]);
  assert.equal(files.get("ž.txt")!.toString(), "ř");
  for (const name of ["../evil", "x/../y", "/absolute", "C:\\evil", "x/CON.txt", "x\0"]) {
    await assert.rejects(zip(new Map([[name, blob]])), /Unsafe/);
  }
});

test("MV3 package matches production assets byte-for-byte, excludes extras and rejects unsafe builds", async t => {
  const { packageExtension } = await import(new URL("../scripts/package.mjs", import.meta.url).href);
  const temp = join(root, ".tools");
  await mkdir(temp, { recursive: true });
  const base = await mkdtemp(join(temp, "package-test-"));
  t.after(() => rm(base, { recursive: true, force: true }));
  const dist = join(base, "dist");
  await cp(join(root, "dist"), dist, { recursive: true });
  for (const extra of [".env", "sidepanel.js.map", "old.zip", "icons/stray.png"]) {
    await writeFile(join(dist, extra), VALID_PAT);
  }
  const path = await packageExtension(base);
  const pkg = JSON.parse(await readFile(join(root, "package.json"), "utf8"));
  assert.equal(path, join(base, ".tools", `atrium-capture-${pkg.version}.zip`));
  const bytes = await readFile(path);
  assert.deepEqual(await readFile(await packageExtension(base)), bytes);
  const files = unpack(bytes);
  assert.equal(files.size, 21);
  assert.deepEqual(files.get("PRIVACY.md"), await readFile(join(root, "PRIVACY.md")));
  assert.deepEqual(files.get("LICENSE.txt"), await readFile(join(root, "../../LICENSE")));
  assert.deepEqual(files.get("LICENSE-noble-hashes.txt"), await readFile(join(root, "node_modules/@noble/hashes/LICENSE")));
  assert.equal(JSON.parse(files.get("manifest.json")!.toString()).manifest_version, 3);
  assert.ok(!bytes.includes(VALID_PAT));
  for (const [name, data] of files) assert.deepEqual(data, await readFile(join(dist, name)));
  const manifest = join(dist, "manifest.json");
  await writeFile(manifest, JSON.stringify({ manifest_version: 3, version: "999.0.0" }));
  await assert.rejects(packageExtension(base), /manifest/);
  await writeFile(manifest, files.get("manifest.json")!);
  const page = join(dist, "overlay.html");
  await writeFile(page, '<script src="stray.js"></script>');
  await assert.rejects(packageExtension(base), /Unpackaged/);
  await writeFile(page, files.get("overlay.html")!);
  const entry = join(dist, "background.js");
  await writeFile(entry, "//# sourceMappingURL=data:application/json;base64,e30=");
  await assert.rejects(packageExtension(base), /Source map/);
  await rm(entry);
  await assert.rejects(packageExtension(base), /ENOENT/);
  if (process.platform !== "win32") {
    await symlink("overlay.js", entry);
    await assert.rejects(packageExtension(base), /Invalid package asset/);
  }
  assert.deepEqual(await readFile(path), bytes);
});

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";
import { crc32 } from "node:zlib";
import {
  clearAllDrafts, deleteDraft, DRAFTS_STORAGE_KEY, loadDraftStore, persistDraftStore, saveDraft,
  upsertDraft,
} from "../src/lib/drafts.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { IDS, makeDraft } from "./helpers.ts";

class Media {
  blobs = new Map<string, Blob>();
  staged = new Set<string>();
  failAdd = false;
  failRead = false;
  failCleanup = false;
  async get(key: string) {
    if (this.failRead) throw new Error("IDB unavailable");
    return this.blobs.get(key);
  }
  async add(key: string, value: Blob) {
    if (this.failAdd || this.blobs.has(key)) throw new Error("Cannot add blob");
    this.blobs.set(key, value);
    this.staged.add(key);
  }
  async prune(keep: ReadonlySet<string>, retired: ReadonlySet<string>) {
    if (this.failCleanup) throw new Error("Cleanup interrupted");
    for (const key of [...retired, ...this.staged]) if (!keep.has(key)) this.blobs.delete(key);
    this.staged.clear();
  }
}

function large(seed = 1) {
  // Insert a private ancillary chunk before IEND in a real PNG.
  const png = readFileSync(new URL("../icons/16.png", import.meta.url));
  const chunk = Buffer.alloc(300_000, seed);
  chunk.writeUInt32BE(chunk.length - 12);
  chunk.write("atRM", 4);
  chunk.writeUInt32BE(crc32(chunk.subarray(4, -4)), chunk.length - 4);
  const bytes = Buffer.concat([png.subarray(0, -12), chunk, png.subarray(-12)]);
  const key = createHash("sha256").update(bytes).digest("hex");
  const draft = makeDraft({
    media: { width: 16, height: 16, mime: "image/png", size_bytes: bytes.length },
    image_data_url: `data:image/png;base64,${bytes.toString("base64")}`,
  });
  return { key, bytes, draft };
}

test("large screenshots use verified content keys and hydrate beside legacy inline drafts", async () => {
  const media = new Media();
  const { draft, key, bytes } = large();
  const inline = makeDraft({ draft_id: IDS.draft2 });
  const storage = createMemoryStorage({ [DRAFTS_STORAGE_KEY]: {
    drafts: [inline], active_draft_id: inline.draft_id, schema_version: 1,
  } });
  await saveDraft(draft, {}, storage, media);
  const raw = JSON.stringify(await storage.get(null));
  assert.ok(raw.length < 4096 && raw.includes(key) && !raw.includes(draft.image_data_url));
  assert.deepEqual(Buffer.from(await media.blobs.get(key)!.arrayBuffer()), bytes);
  assert.deepEqual((await loadDraftStore(storage, media)).drafts, [draft, inline]);
  const second = { ...draft, draft_id: IDS.draft2 };
  await saveDraft(second, {}, storage, media);
  await deleteDraft(draft.draft_id, storage, media);
  assert.equal(media.blobs.size, 1);
  await saveDraft({ ...large(2).draft, draft_id: IDS.draft2 }, {}, storage, media);
  assert.deepEqual([...media.blobs.keys()], [large(2).key]);
  await clearAllDrafts(storage, media);
  assert.equal(media.blobs.size, 0);
});

test("media writes precede a single combined commit; failures retain prior index, queue and bytes", async () => {
  const media = new Media();
  const original = large();
  const storage = createMemoryStorage({ queue: "pending" });
  const saved = await saveDraft(original.draft, {}, storage, media);
  const next = upsertDraft(saved, large(2).draft);
  const before = await storage.get(null);
  const extra = { queue: "done", receipt: "received" };
  media.failAdd = true;
  await assert.rejects(persistDraftStore(next, storage, extra, media));
  assert.deepEqual(await storage.get(null), before);
  media.failAdd = false;
  const writes: Record<string, unknown>[] = [];
  const failing = { ...storage, async set(values: Record<string, unknown>) {
    writes.push(values);
    throw new Error("Quota exceeded");
  } };
  await assert.rejects(persistDraftStore(next, failing, extra, media), /Quota/);
  assert.equal(writes.length, 1);
  assert.deepEqual(Object.keys(writes[0]!).sort(), [DRAFTS_STORAGE_KEY, "queue", "receipt"]);
  assert.deepEqual(await storage.get(null), before);
  assert.deepEqual([...media.blobs.keys()], [original.key]);
  await persistDraftStore(next, storage, extra, media);
  assert.deepEqual(await storage.get(["queue", "receipt"]), extra);
  assert.deepEqual(await loadDraftStore(storage, media), next);
});

test("missing, corrupt or inaccessible media is reported without erasing recoverable work", async () => {
  for (const mode of ["missing", "corrupt", "blocked", "dimensions"]) {
    const storage = createMemoryStorage();
    const media = new Media();
    const { key, draft } = large();
    await saveDraft(draft, {}, storage, media);
    await saveDraft(makeDraft({ draft_id: IDS.draft2 }), {}, storage, media);
    if (mode === "missing") media.blobs.delete(key);
    if (mode === "corrupt") media.blobs.set(key, new Blob([large(2).bytes], { type: "image/png" }));
    if (mode === "blocked") media.failRead = true;
    if (mode === "dimensions") {
      const index = (await storage.get(null))[DRAFTS_STORAGE_KEY] as { drafts: { media: { width: number } }[] };
      index.drafts[1]!.media.width++;
    }
    const before = await storage.get(null);
    const loaded = await loadDraftStore(storage, media);
    assert.equal(loaded.unavailable_count, 1);
    assert.deepEqual(loaded.drafts.map(item => item.draft_id), [IDS.draft2]);
    await assert.rejects(saveDraft(makeDraft(), {}, storage, media), /unavailable/i);
    assert.deepEqual(await storage.get(null), before);
    await clearAllDrafts(storage, media);
    assert.equal(media.blobs.size, 0);
    assert.deepEqual((await loadDraftStore(storage, media)).drafts, []);
  }
});

test("a second failed blob write rolls back the first staging write without touching retained media", async () => {
  const media = new Media();
  const storage = createMemoryStorage({ queue: "pending" });
  const original = large();
  const saved = await saveDraft(original.draft, {}, storage, media);
  const next = upsertDraft(upsertDraft(saved, large(2).draft), { ...large(3).draft, draft_id: IDS.draft2 });
  const before = structuredClone(await storage.get(null));
  const insert = media.add.bind(media);
  let writes = 0;
  media.add = async (key, value) => {
    if (++writes === 2) throw new Error("IDB full");
    await insert(key, value);
  };
  await assert.rejects(persistDraftStore(next, storage, { queue: "done" }, media), /IDB full/);
  assert.equal(writes, 2);
  assert.deepEqual(await storage.get(null), before);
  assert.deepEqual([...media.blobs.keys()], [original.key]);
  assert.deepEqual(await loadDraftStore(storage, media), saved);
});

test("a later load recovers interrupted cleanup and cannot prune a staged concurrent save", async () => {
  const storage = createMemoryStorage();
  const media = new Media();
  await saveDraft(large().draft, {}, storage, media);
  media.failCleanup = true;
  await saveDraft(large(2).draft, {}, storage, media);
  assert.equal(media.blobs.size, 2);
  media.failCleanup = false;
  await loadDraftStore(storage, media);
  assert.deepEqual([...media.blobs.keys()], [large(2).key]);
  let markStaged!: () => void;
  let release!: () => void;
  const staged = new Promise<void>(resolve => { markStaged = resolve; });
  const ready = new Promise<void>(resolve => { release = resolve; });
  const paused = { ...storage, async set(values: Record<string, unknown>) {
    markStaged();
    await ready;
    await storage.set(values);
  } };
  const saving = saveDraft(large(3).draft, {}, paused, media);
  await staged;
  const loading = loadDraftStore(storage, media);
  release();
  await saving;
  assert.deepEqual((await loading).drafts, [large(3).draft]);
  assert.deepEqual([...media.blobs.keys()], [large(3).key]);
});

test("explicit screenshot deletion reports cleanup failure and retries on load", async () => {
  for (const clear of [false, true]) {
    const storage = createMemoryStorage();
    const media = new Media();
    const { draft } = large();
    await saveDraft(draft, {}, storage, media);
    media.failCleanup = true;
    await assert.rejects(clear ? clearAllDrafts(storage, media) : deleteDraft(draft.draft_id, storage, media), /interrupted/);
    media.failCleanup = false;
    assert.deepEqual((await loadDraftStore(storage, media)).drafts, []);
    assert.equal(media.blobs.size, 0);
  }
});

test("recovery only deletes retired PNGs and preserves unrelated blobs", async () => {
  const storage = createMemoryStorage();
  const media = new Media();
  const other = large(2);
  media.blobs.set(other.key, new Blob([other.bytes], { type: "image/png" }));
  const saved = await saveDraft(large().draft, {}, storage, media);
  media.failCleanup = true;
  await persistDraftStore({ ...saved, drafts: [] }, storage, { receipt: "confirmed" }, media, false);
  assert.equal(media.blobs.size, 2);
  media.failCleanup = false;
  await loadDraftStore(storage, media);
  assert.deepEqual([...media.blobs.keys()], [other.key]);
  assert.deepEqual(await storage.get("receipt"), { receipt: "confirmed" });
});

test("rejects mismatched media before publishing a draft", async () => {
  const media = new Media();
  const storage = createMemoryStorage();
  const { draft } = large();
  for (const mismatch of [{ width: 10 }, { height: 11 }, { size_bytes: 10 }]) {
    await assert.rejects(saveDraft({ ...draft, media: { ...draft.media, ...mismatch } }, {}, storage, media));
  }
  assert.deepEqual(await storage.get(null), {});
  assert.equal(media.blobs.size, 0);
});

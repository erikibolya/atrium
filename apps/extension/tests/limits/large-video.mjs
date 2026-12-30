// Opt-in: node apps/extension/tests/limits/large-video.mjs (Node 24, built annotations).
// Synthetic bytes with WebM magic only. No capture, decoding, playback, network or disk media.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { crc32 } from "node:zlib";
import { AtriumApi } from "../../src/lib/api.ts";
import { reviewArchive } from "../../src/lib/archive.ts";
import { MAX_ZIP_BYTES, zip } from "../../src/lib/archive-zip.ts";
import { buildOfflineBundle } from "../../src/lib/offline.ts";
import {
  MAX_VIDEO_BYTES, MemoryRecordingMediaStore, recordingItemToUploadMetadata,
} from "../../src/lib/recording-drafts.ts";
import { BASE_TIME, IDS, VALID_PAT, validViewport } from "../helpers.ts";

const MiB = 1024 ** 2;
const chunk = 4 * MiB;
const size = 500 * MiB;
const type = "video/webm";
assert.equal(MAX_VIDEO_BYTES, size);
assert.equal(MAX_ZIP_BYTES, 640 * MiB);

function draft(size_bytes, draft_id = IDS.draft) {
  return {
    schema_version: 1, draft_id, created_at: BASE_TIME, updated_at: BASE_TIME,
    source: "extension", kind: "video", project_id: null, task_id: null,
    url: "", page_title: "Synthetic video", viewport: validViewport(), summary: "",
    upload_state: "local", annotations: [],
    media: { mime: type, size_bytes, width: 640, height: 480,
      fps: 30, frame_count: 30, duration_ms: 1000 },
  };
}

// Reuse immutable payload storage across all 125 blocks. Compute the reference
// from the generator, independently of Blob reads and the extension's SHA-256.
const block = Buffer.alloc(chunk, 0xa5);
const body = new Blob([block.subarray(8)]);
function stamp(offset) {
  block.writeUInt32BE(offset === 0 ? 0x1a45dfa3 : 0, 0);
  block.writeUInt32BE(offset, 4);
}
const hash = createHash("sha256");
const parts = [];
for (let offset = 0; offset < size; offset += chunk) {
  stamp(offset);
  hash.update(block);
  parts.push(new Blob([block.subarray(0, 8)]), body);
}
const video = new Blob(parts, { type });
assert.equal(video.size, size);
const stored = { artifact_id: IDS.draft2, sha256: `sha256:${hash.digest("hex")}`,
  size_bytes: size, mime: type };

function forbidReads(blob) {
  let attempts = 0;
  for (const method of ["slice", "stream", "arrayBuffer", "bytes", "text"]) {
    blob[method] = () => { attempts++; assert.fail(`unexpected ${method}`); };
  }
  return () => assert.equal(attempts, 0);
}

const submission = recordingItemToUploadMetadata(draft(size));
let requests = 0;
const api = new AtriumApi({
  serverUrl: "https://atrium.test", token: VALID_PAT,
  fetchImpl: async (_, init) => {
    requests++;
    assert.equal(init.body.get("media").size, size);
    return Response.json({
      capture: { id: IDS.capture, kind: "video", media: { ...submission.media, ...stored } },
      round: { id: IDS.round, artifacts: [{ kind: "video", ...stored }] },
      uploaded_parts: [{ part_name: "media", ...stored }],
    });
  },
});
const submit = mediaBlob => api.submitCapture({ projectId: IDS.project, submission, mediaBlob });
const oversized = new Blob([video, "x"], { type });
const checkUnread = forbidReads(oversized);
await assert.rejects(submit(oversized), { status: 422, code: "validation_failed" });
checkUnread();
assert.equal(requests, 0);

const bundle = buildOfflineBundle([], { now: BASE_TIME, recordings: [draft(size)] });
let gets = 0;
const noStore = { async get() { gets++; assert.fail("unexpected media lookup"); } };
await assert.rejects(reviewArchive({ ...bundle, recordings: [draft(size + 1)] }, noStore, []), /Invalid/);
await assert.rejects(reviewArchive({ ...bundle, recordings: [
  draft(size), draft(140 * MiB + 1, IDS.draft2),
] }, noStore, []), /640 MiB/);
assert.equal(gets, 0);
// Single one-byte name: 30+1 local, 46+1 central, 22 end => limit + 1.
const tooLarge = new Blob([video, video.slice(0, 140 * MiB - 99)]);
const checkNoCRC = forbidReads(tooLarge);
await assert.rejects(zip(new Map([["v", tooLarge]])), /640 MiB/);
checkNoCRC();

// Exercise the real receipt verifier. Only the transport is replaced.
const upload = new Blob([video], { type });
let consumed = 0;
upload.arrayBuffer = upload.stream = () => assert.fail("whole video read");
upload.slice = (start, end) => {
  assert.equal(start, consumed);
  assert.equal(end, start + chunk);
  const piece = Blob.prototype.slice.call(upload, start, end);
  piece.arrayBuffer = async () => {
    const bytes = await Blob.prototype.arrayBuffer.call(piece);
    assert.equal(start, consumed);
    consumed += bytes.byteLength;
    return bytes;
  };
  return piece;
};
assert.equal((await submit(upload)).capture_id, IDS.capture);
assert.equal(requests, 1);
assert.equal(consumed, size);

const store = new MemoryRecordingMediaStore();
await store.put(IDS.draft, video);
const archive = await reviewArchive(bundle, store, [{ ...draft(size), media_revision: await store.revision(IDS.draft) }]);
assert.equal(archive.type, "application/zip");
assert.ok(archive.size > size && archive.size <= MAX_ZIP_BYTES);

// Independently follow ZIP32 offsets; bound reads even for malformed headers.
async function read(start, length) {
  assert.ok(length <= chunk && start >= 0 && start + length <= archive.size);
  return Buffer.from(await archive.slice(start, start + length).arrayBuffer());
}
const end = await read(archive.size - 22, 22);
assert.equal(end.readUInt32LE(), 0x06054b50);
const directoryStart = end.readUInt32LE(16);
const directory = await read(directoryStart, end.readUInt32LE(12));
assert.equal(directoryStart + directory.length, archive.size - 22);
const path = `media/${IDS.draft}.webm`;
const names = new Set();
let cursor = 0;
let offset = 0;
for (let i = 0; i < end.readUInt16LE(10); i++) {
  const entry = directory.subarray(cursor);
  assert.equal(entry.readUInt32LE(), 0x02014b50);
  assert.equal(entry.readUInt32LE(42), offset);
  const n = entry.readUInt16LE(28);
  const name = entry.toString("utf8", 46, 46 + n);
  assert.ok(!names.has(name));
  names.add(name);
  const local = await read(offset, 30 + n);
  assert.equal(local.readUInt32LE(), 0x04034b50);
  assert.equal(local.readUInt16LE(8), 0);
  assert.deepEqual(local.subarray(4, 30), entry.subarray(6, 32));
  assert.equal(local.toString("utf8", 30), name);
  const length = entry.readUInt32LE(20);
  assert.equal(entry.readUInt32LE(24), length);
  const start = offset + local.length + local.readUInt16LE(28);
  let crc = 0;
  if (name === path) {
    assert.equal(length, size);
    for (let pos = 0; pos < length; pos += chunk) {
      const bytes = await read(start + pos, chunk);
      stamp(pos);
      assert.ok(bytes.equals(block), `ZIP payload differs at block ${pos / chunk}`);
      crc = crc32(bytes, crc);
    }
  } else {
    const bytes = await read(start, length);
    crc = crc32(bytes);
    if (name === "recordings.json") {
      const [item] = JSON.parse(bytes.toString()).recordings;
      assert.equal(item.draft_id, IDS.draft);
      assert.equal(item.media.size_bytes, size);
      assert.ok(!item.media_omitted && !item.media_data_url);
    }
  }
  assert.equal(crc, entry.readUInt32LE(16), name);
  cursor += 46 + n + entry.readUInt16LE(30) + entry.readUInt16LE(32);
  offset = start + length;
}
assert.equal(cursor, directory.length);
assert.equal(offset, directoryStart);
assert.deepEqual(names, new Set([...Object.keys(bundle.files), path]));
assert.ok(names.has("recordings.json") && names.has("review.md"));
console.log(`Node ${process.version}: 500 MiB, ${consumed / chunk} SHA-256 slices, ZIP ${archive.size} bytes, ` +
  `content/CRC and preflight limits OK; peak RSS ${process.resourceUsage().maxRSS} KiB`);

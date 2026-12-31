// Invoked only by the ignored p5_04_large_video Rust integration test.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { createReadStream, openAsBlob } from "node:fs";
import { join } from "node:path";
import { AtriumApi } from "../../../src/lib/api.ts";
import { MAX_VIDEO_BYTES, recordingItemToUploadMetadata } from "../../../src/lib/recording-drafts.ts";
import { BASE_TIME, IDS, validViewport } from "../../helpers.ts";
import { generate, limit, timing, verify } from "./webm.mjs";

let input = "";
for await (const chunk of process.stdin) input += chunk;
const { serverUrl, projectId, token, directory } = JSON.parse(input);
assert.match(serverUrl, /^http:\/\/127\.0\.0\.1:\d+$/);
assert.equal(MAX_VIDEO_BYTES, limit);
const path = join(directory, "synthetic.webm");
const growVoid = generate(path);
verify(path);
const hash = createHash("sha256");
for await (const chunk of createReadStream(path)) hash.update(chunk);
const sha256 = `sha256:${hash.digest("hex")}`;
const type = "video/webm";
const submission = recordingItemToUploadMetadata({
  schema_version: 1, draft_id: IDS.draft, created_at: BASE_TIME, updated_at: BASE_TIME,
  source: "extension", kind: "video", project_id: projectId, task_id: null,
  url: "", page_title: "Synthetic VP8", viewport: validViewport(), summary: "",
  upload_state: "local", annotations: [], media: { mime: type, size_bytes: limit, ...timing },
});
let requests = 0;
const route = `/api/v1/projects/${projectId}/captures`;
const api = new AtriumApi({
  serverUrl, token,
  fetchImpl(url, init) {
    requests++;
    assert.equal(url, serverUrl + route);
    assert.equal(init.method, "POST");
    return fetch(url, init);
  },
});
const receipt = await api.submitCapture({
  projectId, submission, mediaBlob: await openAsBlob(path, { type }), idempotencyKey: "at-limit",
});
assert.equal(requests, 1);
assert.equal(receipt.capture.kind, "video");
assert.equal(receipt.uploaded_parts.length, 1);
const [part] = receipt.uploaded_parts;
assert.equal(part.part_name, "media");
assert.equal(part.size_bytes, limit);
assert.equal(part.mime, type);
assert.equal(part.sha256, sha256);
assert.equal(receipt.capture.media.artifact_id, part.artifact_id);
assert.equal(receipt.round.artifacts[0].artifact_id, part.artifact_id);

// Only after receipt verification has finished, reuse the sparse file for +1.
growVoid();
verify(path, limit + 1);
const oversized = await openAsBlob(path, { type });
assert.equal(oversized.size, limit + 1);
await assert.rejects(api.submitCapture({ projectId, submission, mediaBlob: oversized }),
  { status: 422, code: "validation_failed" });
assert.equal(requests, 1);
// Bypass only the extension's size guard to exercise the multipart field cap.
const body = new FormData();
body.append("metadata", JSON.stringify(submission));
body.append("media", oversized, "capture.webm");
await assert.rejects(api.request(route, {
  method: "POST", body, headers: { "Idempotency-Key": "over-limit" },
}), { status: 413, code: "payload_too_large", details: { max_bytes: limit } });
assert.equal(requests, 2);
console.error(`VP8 verified; receipt ${sha256}; +1 rejected locally and HTTP 413; Node peak RSS ${process.resourceUsage().maxRSS} KiB`);
console.log(JSON.stringify({ capture: receipt.capture_id, round: receipt.round_id, part }));

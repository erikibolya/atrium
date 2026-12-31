import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import { mediaDigest } from "../src/lib/media-digest.ts";

const chunk = 4 * 1024 * 1024;

test("media digest matches native SHA-256 across exact and partial 4 MiB slices", async () => {
  const bytes = new Uint8Array(2 * chunk + 65);
  bytes[0] = 128;
  bytes[chunk - 1] = 255;
  bytes[chunk] = 42;
  bytes[2 * chunk] = 17;
  for (const length of [0, 1, chunk, chunk + 1, bytes.length]) {
    const data = bytes.subarray(0, length);
    const blob = new Blob([data]);
    let offset = 0;
    let reading = false;
    blob.slice = (start, end) => {
      assert.equal(reading, false);
      assert.equal(start, offset);
      offset = Math.min(offset + chunk, length);
      assert.equal(end, offset);
      const slice = Blob.prototype.slice.call(blob, start, end);
      slice.arrayBuffer = async () => {
        reading = true;
        const buffer = await Blob.prototype.arrayBuffer.call(slice);
        reading = false;
        return buffer;
      };
      return slice;
    };
    assert.equal(await mediaDigest(blob), `sha256:${createHash("sha256").update(data).digest("hex")}`);
    assert.equal(offset, length);
  }
});

test("incomplete or failed reads never return a partial digest", async () => {
  const blob = new Blob(["abc"]);
  blob.slice = () => new Blob(["ab"]);
  await assert.rejects(mediaDigest(blob), /Incomplete media read/);
  blob.slice = () => { throw new Error("read failed"); };
  await assert.rejects(mediaDigest(blob), /read failed/);
});

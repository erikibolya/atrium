import { sha256 } from "@noble/hashes/sha2.js";
import { bytesToHex } from "@noble/hashes/utils.js";

const SLICE_BYTES = 4 * 1024 * 1024;

/** Rust hashes the raw byte sequence, unlike the queue's per-slice fingerprint. */
export async function mediaDigest(media: Blob): Promise<string> {
  const hash = sha256.create();
  for (let start = 0; start < media.size; start += SLICE_BYTES) {
    const end = Math.min(start + SLICE_BYTES, media.size);
    const bytes = await media.slice(start, end).arrayBuffer();
    if (bytes.byteLength !== end - start) throw new Error("Incomplete media read.");
    hash.update(new Uint8Array(bytes));
  }
  return `sha256:${bytesToHex(hash.digest())}`;
}

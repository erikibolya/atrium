import { isUuidV7, SHA256_PATTERN } from "@atrium/annotations";
import { crc32 } from "./archive-zip.ts";
import { normalizeServerUrl, requireExpectedConnection, validatePat, validatePatProfile, type ConnectionConfig } from "./config.ts";
import { matchesConnection, receiptMedia, type UploadReceipt } from "./offline.ts";
import { bytesToBase64 } from "./recording-drafts.ts";

export type ContactSheet =
  | { state: "available"; png: string; times: number[] }
  | { state: "unavailable" };

const MAX_PNG = 512 * 1024;
const MAX_JSON = 8 * 1024 * 1024;

function check(value: unknown): asserts value {
  if (!value) throw Error("Preview unavailable");
}

function bounded(value: unknown, limit: number): value is number {
  return typeof value === "number" && Number.isInteger(value) && value > 0 && value <= limit;
}

export function sheetKey(config: ConnectionConfig, receipt?: UploadReceipt): string | undefined {
  try {
    if (!receipt || receipt.kind !== "video" || !config.connected_at || !config.profile ||
        !matchesConnection(receipt, config) || normalizeServerUrl(config.server_url) !== config.server_url ||
        !isUuidV7(receipt.project_id) || !isUuidV7(receipt.account_id) || !isUuidV7(receipt.draft_id) ||
        !isUuidV7(receipt.capture_id) || !isUuidV7(receipt.round_id) || receipt.capture_id === receipt.round_id) return;
    validatePat(config.token);
    validatePatProfile(config.profile);
    const scopes = config.profile.scopes;
    const canRead = (resource: string) => scopes.includes(`${resource}:read`) || scopes.includes(`${resource}:*`);
    if (!(canRead("capture") || canRead("task")) || !(canRead("artifact") || canRead("design"))) return;
    const media = receiptMedia(receipt.media);
    if (media) return JSON.stringify([receipt.capture_id, receipt.round_id, receipt.draft_id, receipt.created_at, media]);
  } catch {
    return;
  }
}

function record(value: unknown): asserts value is Record<string, unknown> {
  check(value && typeof value === "object" && !Array.isArray(value));
}

async function readBytes(stream: ReadableStream<Uint8Array>, limit: number, signal: AbortSignal) {
  const reader = stream.getReader();
  let bytes = new Uint8Array(Math.min(limit, 16 * 1024));
  let length = 0;
  const cancel = () => { void reader.cancel().catch(() => {}); };
  signal.addEventListener("abort", cancel, { once: true });
  try {
    while (true) {
      const { done, value } = await reader.read();
      signal.throwIfAborted();
      if (done) return bytes.subarray(0, length);
      check(length + value.length <= limit);
      if (length + value.length > bytes.length) {
        const larger = new Uint8Array(Math.min(limit, Math.max(bytes.length * 2, length + value.length)));
        larger.set(bytes);
        bytes = larger;
      }
      bytes.set(value, length);
      length += value.length;
    }
  } finally {
    signal.removeEventListener("abort", cancel);
    cancel();
  }
}

// Only the server encoder's non-interlaced RGB8 layout, with no ancillary chunks.
async function verifyPng(
  bytes: Uint8Array<ArrayBuffer>, width: number, height: number, sha: string, signal: AbortSignal,
) {
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  check(sha === `sha256:${Array.from(hash, b => b.toString(16).padStart(2, "0")).join("")}`);
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.length);
  check(view.getUint32(0) === 0x89504e47 && view.getUint32(4) === 0x0d0a1a0a);
  let offset = 8;
  function chunk(type: string) {
    const length = view.getUint32(offset);
    const end = offset + length + 8;
    check(end + 4 <= bytes.length && String.fromCharCode(...bytes.subarray(offset + 4, offset + 8)) === type &&
      crc32(bytes.subarray(offset + 4, end)) === view.getUint32(end));
    const data = bytes.subarray(offset + 8, end);
    offset = end + 4;
    return data;
  }
  check(chunk("IHDR").length === 13 && view.getUint32(16) === width && view.getUint32(20) === height &&
    bytes[24] === 8 && bytes[25] === 2 && bytes[26] === 0 && bytes[27] === 0 && bytes[28] === 0);
  const compressed = new Uint8Array(bytes.length);
  let length = 0;
  while (offset + 12 < bytes.length) {
    const data = chunk("IDAT");
    compressed.set(data, length);
    length += data.length;
  }
  check(length && chunk("IEND").length === 0 && offset === bytes.length);
  const stride = 1 + width * 3;
  const pixels = await readBytes(new Blob([compressed.subarray(0, length)]).stream()
    .pipeThrough(new DecompressionStream("deflate")), stride * height, signal);
  check(pixels.length === stride * height);
  for (let i = 0; i < pixels.length; i += stride) check(pixels[i]! <= 4);
}

// The router supplies fetchFor(config.server_url, config) and rechecks the
// connection and stored receipt before releasing the result to the panel.
export async function readContactSheet(
  fetchImpl: typeof fetch, config: ConnectionConfig, expected: unknown, receipt: UploadReceipt,
  cancelled?: AbortSignal,
): Promise<ContactSheet> {
  const controller = new AbortController();
  const signal = cancelled ? AbortSignal.any([controller.signal, cancelled]) : controller.signal;
  let timer: ReturnType<typeof setTimeout>;
  const deadline = new Promise<never>((_, reject) => {
    timer = setTimeout(() => { controller.abort(); reject(Error("Timeout")); }, 30_000);
  });
  async function load(): Promise<ContactSheet> {
    check(expected);
    requireExpectedConnection(config, expected);
    check(sheetKey(config, receipt) && receipt.media);
    const base = config.server_url;
    const { capture_id, project_id, round_id, account_id } = receipt;

    async function get(path: string, size?: number) {
      signal.throwIfAborted();
      const url = `${base}/api/v1/${path}`;
      const mime = size ? "image/png" : "application/json";
      const response = await fetchImpl(url, {
        method: "GET", signal, cache: "no-store", credentials: "omit", redirect: "error",
        headers: { Authorization: `Bearer ${config.token}`, Accept: mime },
      });
      const { headers, body } = response;
      try {
        check(!signal.aborted && response.status === 200 && !response.redirected &&
          (!response.url || response.url === url) && response.type !== "opaqueredirect" && body &&
          headers.get("content-type")?.split(";")[0]?.trim().toLowerCase() === mime);
        if (path.startsWith("artifacts/")) {
          check(headers.get("cache-control")?.split(",").some(v => v.trim().toLowerCase() === "no-store"));
        }
        if (size) check(headers.get("x-atrium-preview-state") === "available");
        const length = headers.get("content-length");
        if (length !== null) check(/^\d+$/.test(length) &&
          (size ? Number(length) === size : Number(length) <= MAX_JSON));
      } catch (error) {
        void body?.cancel().catch(() => {});
        throw error;
      }
      const bytes = await readBytes(body, size ?? MAX_JSON, signal);
      if (size) check(bytes.length === size);
      return bytes;
    }
    async function json(path: string) {
      const value: unknown = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(await get(path)));
      record(value);
      return value;
    }

    const capture = await json(`captures/${capture_id}`);
    const { media, derivation, created_by } = capture;
    record(created_by);
    record(media);
    record(derivation);
    check(capture.schema_version === 1 && capture.id === capture_id && capture.project_id === project_id &&
      capture.round_id === round_id && created_by.kind === "user" && created_by.id === account_id &&
      capture.source === "extension" && capture.status === "submitted" && capture.kind === "video");
    const { width, height, duration_ms } = receipt.media;
    check(Object.entries(receipt.media).every(([key, value]) => media[key] === value) &&
      derivation.status === "ready" && Array.isArray(derivation.artifacts));
    const sheets = derivation.artifacts.filter(a => a?.kind === "contact_sheet");
    check(sheets.length === 1);
    const item: unknown = sheets[0];
    record(item);
    const { artifact_id, size_bytes, sha256, timestamps_ms: times } = item;
    check(item.status === "ready" && item.source_artifact_id === media.artifact_id &&
      isUuidV7(artifact_id) && artifact_id !== media.artifact_id && item.mime === "image/png" &&
      bounded(size_bytes, MAX_PNG) && typeof sha256 === "string" && SHA256_PATTERN.test(sha256));
    // visual/derivation/contact.rs fits each tile into 160×90 without upscaling.
    const divisor = Math.max(width * 9, height * 16, 1440);
    const dimension = (n: number) => 2 * Math.max(1, Math.round(n * 1440 / divisor));
    check(item.width === dimension(width) && item.height === dimension(height) &&
      Array.isArray(times) && times.length === 4 && times.every((t, i) =>
        Number.isInteger(t) && t >= 0 && t <= duration_ms && (!i || t > times[i - 1])));

    const path = `artifacts/${artifact_id}/preview`;
    const descriptor = await json(`${path}/descriptor`);
    check(descriptor.state === "available" && descriptor.project_id === project_id &&
      descriptor.artifact_id === artifact_id && descriptor.mime === item.mime &&
      descriptor.size_bytes === size_bytes && descriptor.sha256 === sha256);
    const bytes = await get(path, size_bytes);
    await verifyPng(bytes, item.width, item.height, sha256, signal);
    signal.throwIfAborted();
    return { state: "available", png: bytesToBase64(bytes), times };
  }
  try {
    return await Promise.race([load(), deadline]);
  } catch {
    return { state: "unavailable" };
  } finally {
    clearTimeout(timer!);
  }
}

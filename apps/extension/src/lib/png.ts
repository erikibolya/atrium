/**
 * PNG data URL helpers: read natural pixel dimensions + byte size from the IHDR header without
 * decoding the image, and convert a data URL to a Blob for multipart upload. Pure JS (atob/Blob),
 * usable in the service worker and Node tests.
 */

export const PNG_DATA_URL_PREFIX = "data:image/png;base64,";
const BASE64_PATTERN = /^[A-Za-z0-9+/]+={0,2}$/;
const PNG_SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

export interface PngInfo {
  mime: "image/png";
  width: number;
  height: number;
  size_bytes: number;
}

function decodeAsciiBytes(base64: string): Uint8Array {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

/** Parse and validate a PNG data URL; returns natural width/height and decoded byte size. */
export function parsePngDataUrl(dataUrl: string): PngInfo {
  if (typeof dataUrl !== "string" || !dataUrl.startsWith(PNG_DATA_URL_PREFIX)) {
    throw new Error("Expected a PNG data URL.");
  }
  const payload = dataUrl.slice(PNG_DATA_URL_PREFIX.length);
  if (payload.length < 32 || payload.length % 4 !== 0 || !BASE64_PATTERN.test(payload)) {
    throw new Error("Invalid PNG data URL.");
  }
  const padding = payload.endsWith("==") ? 2 : payload.endsWith("=") ? 1 : 0;
  const sizeBytes = (payload.length / 4) * 3 - padding;
  if (sizeBytes < 24) throw new Error("Invalid PNG data URL.");

  const header = decodeAsciiBytes(payload.slice(0, 32));
  for (let i = 0; i < PNG_SIGNATURE.length; i += 1) {
    if (header[i] !== PNG_SIGNATURE[i]) throw new Error("Invalid PNG data URL.");
  }
  const chunkType = String.fromCharCode(
    header[12] ?? 0,
    header[13] ?? 0,
    header[14] ?? 0,
    header[15] ?? 0,
  );
  if (chunkType !== "IHDR") throw new Error("Invalid PNG data URL.");
  const width =
    ((header[16]! << 24) | (header[17]! << 16) | (header[18]! << 8) | header[19]!) >>> 0;
  const height =
    ((header[20]! << 24) | (header[21]! << 16) | (header[22]! << 8) | header[23]!) >>> 0;
  if (width === 0 || height === 0 || width > 0x7fff_ffff || height > 0x7fff_ffff) {
    throw new Error("Invalid PNG data URL.");
  }
  return { mime: "image/png", width, height, size_bytes: sizeBytes };
}

/** Convert a PNG data URL into a Blob for multipart upload. */
export function pngDataUrlToBlob(dataUrl: string): Blob {
  parsePngDataUrl(dataUrl);
  const payload = dataUrl.slice(PNG_DATA_URL_PREFIX.length);
  const bytes = decodeAsciiBytes(payload);
  const buffer = new ArrayBuffer(bytes.length);
  new Uint8Array(buffer).set(bytes);
  return new Blob([buffer], { type: "image/png" });
}

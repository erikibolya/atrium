/** UUIDv7 helpers for local draft IDs (docs/CONTRACTS.md §1.1). */
import { UUID_V7_PATTERN } from "./constants.js";

export function isUuidV7(value: unknown): value is string {
  return typeof value === "string" && UUID_V7_PATTERN.test(value);
}

/** Fill `length` bytes from CSPRNG when available (browser + Node 24); Math.random fallback. */
export function randomBytes(length: number): Uint8Array {
  if (!Number.isInteger(length) || length < 0) {
    throw new RangeError("length must be a non-negative integer");
  }
  const bytes = new Uint8Array(length);
  const cryptoObj = (
    globalThis as {
      crypto?: { getRandomValues?: (array: Uint8Array) => Uint8Array };
    }
  ).crypto;
  if (cryptoObj && typeof cryptoObj.getRandomValues === "function") {
    cryptoObj.getRandomValues(bytes);
    return bytes;
  }
  for (let i = 0; i < length; i += 1) {
    bytes[i] = Math.floor(Math.random() * 256);
  }
  return bytes;
}

function hex(bytes: Uint8Array): string {
  let out = "";
  for (const byte of bytes) out += byte.toString(16).padStart(2, "0");
  return out;
}

/**
 * Generate a canonical lowercase UUIDv7: 48-bit Unix ms timestamp, version 7, RFC 4122 variant.
 * `random` is injectable for deterministic tests and must return at least 10 bytes.
 */
export function newUuidV7(
  nowMs: number = Date.now(),
  random: (length: number) => Uint8Array = randomBytes,
): string {
  if (!Number.isFinite(nowMs) || nowMs < 0 || nowMs > 0xffff_ffff_ffff) {
    throw new RangeError("nowMs must be a finite 48-bit Unix millisecond timestamp");
  }
  const timestamp = Math.floor(nowMs);
  const rand = random(10);
  if (!(rand instanceof Uint8Array) || rand.length < 10) {
    throw new TypeError("random must return a Uint8Array with at least 10 bytes");
  }
  const bytes = new Uint8Array(16);
  let remaining = timestamp;
  for (let i = 5; i >= 0; i -= 1) {
    bytes[i] = remaining % 256;
    remaining = Math.floor(remaining / 256);
  }
  bytes[6] = 0x70 | (rand[0]! & 0x0f);
  bytes[7] = rand[1]!;
  bytes[8] = 0x80 | (rand[2]! & 0x3f);
  for (let i = 3; i < 10; i += 1) bytes[i + 6] = rand[i]!;

  const h = hex(bytes);
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

/** Extract the 48-bit Unix ms timestamp embedded in a UUIDv7, or null when invalid. */
export function uuidV7Timestamp(value: unknown): number | null {
  if (!isUuidV7(value)) return null;
  const first12 = value.replace(/-/g, "").slice(0, 12);
  return Number.parseInt(first12, 16);
}

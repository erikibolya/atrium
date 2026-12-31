// Deterministic utility helpers for the Atrium legacy import converter.
// Dependency-free Node 24 ESM. No network, no database, no clock access.

import { createHash } from "node:crypto";

/** Fixed UUIDv7 timestamp prefix (2026-01-01T00:00:00.000Z) so generated ids are deterministic. */
const FIXED_UUIDV7_MS = 1_767_225_600_000;

export const ID_NAMESPACE = "atrium.legacy-import.v1";

export function sha256Hex(data) {
  return createHash("sha256").update(data).digest("hex");
}

export function sha256Prefixed(data) {
  return `sha256:${sha256Hex(data)}`;
}

// Rust's BTreeMap orders UTF-8 by scalar value, JS sorts UTF-16 code units.
function scalarOrder(a, b) {
  for (let i = 0; i < a.length && i < b.length;) {
    const left = a.codePointAt(i), right = b.codePointAt(i);
    if (left !== right) return left - right;
    i += left > 0xffff ? 2 : 1;
  }
  return a.length - b.length;
}

export function canonicalize(value, previous = false) {
  if (Array.isArray(value)) {
    return value.map(item => canonicalize(item, previous));
  }
  if (value && typeof value === "object") {
    const out = Object.create(null);
    const keys = Object.keys(value).sort(previous ? undefined : scalarOrder);
    for (const key of keys) {
      const entry = value[key];
      if (entry !== undefined) {
        out[key] = canonicalize(entry, previous);
      }
    }
    // Ordinary objects always enumerate array-index keys first, even when
    // inserted in lexical order. Override enumeration only where needed.
    if (!previous && keys.some(key => /^(0|[1-9]\d{0,9})$/.test(key))) {
      return new Proxy(out, { ownKeys: () => keys });
    }
    return out;
  }
  return value;
}

export function stableJson(value) {
  return `${JSON.stringify(canonicalize(value), null, 2)}\n`;
}

export function previousJson(value) {
  return `${JSON.stringify(canonicalize(value, true), null, 2)}\n`;
}

/**
 * Deterministic UUIDv7-shaped identifier derived from namespace + source + entity kind + legacy id.
 * The timestamp prefix is fixed and the remaining bits come from SHA-256, so identical input yields
 * identical ids on every run and device. These are draft/import ids for `legacy_id_map`; the server
 * remains the authority for idempotency via `(source_system, entity_kind, legacy_id)`.
 */
export function deterministicUuidV7(sourceSystem, entityKind, legacyId) {
  const digest = createHash("sha256")
    .update(`${ID_NAMESPACE}\0${sourceSystem}\0${entityKind}\0${legacyId}`, "utf8")
    .digest();
  const bytes = Buffer.alloc(16);
  bytes.writeUIntBE(FIXED_UUIDV7_MS, 0, 6);
  bytes[6] = 0x70 | (digest[0] & 0x0f);
  bytes[7] = digest[1];
  bytes[8] = 0x80 | (digest[2] & 0x3f);
  for (let index = 0; index < 7; index += 1) {
    bytes[9 + index] = digest[3 + index];
  }
  const hex = bytes.toString("hex");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20, 32)}`;
}

export function isUuidV7(value) {
  return (
    typeof value === "string" &&
    /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(value)
  );
}

export function dedupeKey(sourceSystem, entityKind, legacyId) {
  return `${sourceSystem}:${entityKind}:${legacyId}`;
}

export function storageKeyForSha256Hex(hex) {
  if (!/^[0-9a-f]{64}$/.test(hex)) {
    throw new Error("invalid sha256 hex");
  }
  return `sha256/${hex.slice(0, 2)}/${hex.slice(2, 4)}/${hex}`;
}

export function isPlainObject(value) {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value) &&
    (Object.getPrototypeOf(value) === Object.prototype || Object.getPrototypeOf(value) === null);
}

export function truncateChars(value, maxChars, marker = "…[truncated]") {
  const text = String(value);
  const chars = Array.from(text);
  if (chars.length <= maxChars) {
    return { value: text, truncated: false };
  }
  const markerChars = Array.from(marker);
  const keep = Math.max(0, maxChars - markerChars.length);
  return { value: chars.slice(0, keep).join("") + marker, truncated: true };
}

export function truncateBytes(value, maxBytes, marker = "\n[truncated]") {
  const text = String(value);
  const buffer = Buffer.from(text, "utf8");
  if (buffer.length <= maxBytes) {
    return { value: text, truncated: false };
  }
  const markerBytes = Buffer.byteLength(marker, "utf8");
  if (markerBytes >= maxBytes) {
    // Keep only complete UTF-8 boundary prefix.
    return { value: Buffer.from(buffer.subarray(0, maxBytes)).toString("utf8").replace(/\uFFFD+$/u, ""), truncated: true };
  }
  const limit = maxBytes - markerBytes;
  let end = limit;
  // Back up past UTF-8 continuation bytes so the result never splits a code point.
  while (end > 0 && (buffer[end] & 0xc0) === 0x80) {
    end -= 1;
  }
  return { value: `${buffer.subarray(0, end).toString("utf8")}${marker}`, truncated: true };
}

const SLUG_RE = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;

export function isValidSlug(value) {
  return typeof value === "string" && value.length > 0 && value.length <= 80 && SLUG_RE.test(value);
}

export function slugify(value, fallback = "imported") {
  let slug = String(value ?? "")
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/-+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 72)
    .replace(/-+$/g, "");
  if (!slug || !SLUG_RE.test(slug)) {
    slug = fallback;
  }
  return slug;
}

// Preserve the two original v1 candidates for already approved bundles.
// UUIDv7's timestamp prefix is fixed; use digest bits for further collisions.
export function deduplicateSlug(slug, id, used) {
  const first = slugify(`${slug}-${id.slice(0, 8)}`, `project-${id.slice(0, 8)}`);
  if (!used.has(first)) return first;
  const second = `project-${id.slice(0, 13)}`;
  if (!used.has(second)) return second;
  const base = `project-${id.slice(-12)}`;
  let candidate = base;
  for (let n = 2; used.has(candidate); n++) candidate = `${base}-${n}`;
  return candidate;
}

export function normalizeTimestamp(value, path, errors) {
  if (typeof value !== "string" || value.length < 20 || value.length > 64) {
    errors.push({ code: "invalid_timestamp", path, message: "Must be an RFC 3339 timestamp." });
    return null;
  }
  const match = /^(\d{4})-(\d{2})-(\d{2})[Tt](\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,9}))?(Z|[+-]\d{2}:\d{2})$/.exec(value.trim());
  if (!match) {
    errors.push({ code: "invalid_timestamp", path, message: "Must be an RFC 3339 timestamp." });
    return null;
  }
  const [, year, month, day, hour, minute, second, fraction, zone] = match;
  // Import v1 requires 24-byte UTC timestamps (.sssZ). Truncate finer source
  // precision without rounding across a second or changing existing plan hashes.
  const fractionMs = fraction ? Number(fraction.padEnd(3, "0").slice(0, 3)) : 0;
  const base = Date.UTC(
    Number(year), Number(month) - 1, Number(day),
    Number(hour), Number(minute), Number(second), fractionMs,
  );
  if (!Number.isFinite(base)) {
    errors.push({ code: "invalid_timestamp", path, message: "Must be an RFC 3339 timestamp." });
    return null;
  }
  let offsetMinutes = 0;
  if (zone !== "Z") {
    const hours = Number(zone.slice(1, 3));
    const minutes = Number(zone.slice(4, 6));
    if (hours > 23 || minutes > 59) {
      errors.push({ code: "invalid_timestamp", path, message: "Must be a valid RFC 3339 timestamp." });
      return null;
    }
    const sign = zone[0] === "-" ? -1 : 1;
    offsetMinutes = sign * (hours * 60 + minutes);
  }
  const utc = new Date(base - offsetMinutes * 60_000);
  if (Number.isNaN(utc.getTime())) {
    errors.push({ code: "invalid_timestamp", path, message: "Must be an RFC 3339 timestamp." });
    return null;
  }
  // Validate that the wall-clock calendar components round-trip (e.g. reject 2026-02-31).
  const check = new Date(base);
  if (
    check.getUTCFullYear() !== Number(year) ||
    check.getUTCMonth() + 1 !== Number(month) ||
    check.getUTCDate() !== Number(day) ||
    check.getUTCHours() !== Number(hour) ||
    check.getUTCMinutes() !== Number(minute) ||
    check.getUTCSeconds() !== Number(second)
  ) {
    errors.push({ code: "invalid_timestamp", path, message: "Must be a valid RFC 3339 timestamp." });
    return null;
  }
  return utc.toISOString();
}

export function compareStrings(a, b) {
  if (a < b) return -1;
  if (a > b) return 1;
  return 0;
}

export function sortByKey(array, keyFn) {
  return [...array].sort((left, right) => compareStrings(keyFn(left), keyFn(right)));
}

export function clamp(value, min, max) {
  return Math.min(max, Math.max(min, value));
}

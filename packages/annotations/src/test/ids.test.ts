import test from "node:test";
import assert from "node:assert/strict";
import { isUuidV7, newUuidV7, randomBytes, uuidV7Timestamp } from "../ids.js";
import { IDS, TIMESTAMP } from "./fixtures.js";

test("newUuidV7 encodes the 48-bit timestamp, version 7 and RFC 4122 variant", () => {
  const now = Date.parse(TIMESTAMP); // 0x019b2c6f... style timestamp
  const fixed = new Uint8Array(10).fill(0xab);
  const id = newUuidV7(now, () => fixed);
  assert.match(id, /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  assert.equal(id.slice(14, 15), "7");
  assert.ok(["8", "9", "a", "b"].includes(id[19]!));
  assert.equal(uuidV7Timestamp(id), now);
  assert.equal(isUuidV7(id), true);
  assert.equal(id, newUuidV7(now, () => fixed));
});

test("newUuidV7 clamps random version/variant nibbles", () => {
  const now = 0x010203040506;
  const zero = new Uint8Array(10); // all zero
  const id = newUuidV7(now, () => zero);
  assert.equal(id, "01020304-0506-7000-8000-000000000000");
  const ones = new Uint8Array(10).fill(0xff);
  const id2 = newUuidV7(now, () => ones);
  assert.equal(id2, "01020304-0506-7fff-bfff-ffffffffffff");
  assert.equal(uuidV7Timestamp(id2), now);
});

test("UUIDv7 validation rejects other versions, uppercase and non-canonical strings", () => {
  assert.equal(isUuidV7(IDS.capture), true);
  assert.equal(isUuidV7("0193b7a2-5c1e-4f30-9a44-2b8f1c6d9e30"), false); // v4
  assert.equal(isUuidV7("0193b7a2-5c1e-7f30-1a44-2b8f1c6d9e30"), false); // variant 1
  assert.equal(isUuidV7("0193B7A2-5C1E-7F30-9A44-2B8F1C6D9E30"), false); // uppercase
  assert.equal(isUuidV7("0193b7a25c1e7f309a442b8f1c6d9e30"), false);
  assert.equal(isUuidV7(null), false);
  assert.equal(uuidV7Timestamp("not-a-uuid"), null);
});

test("newUuidV7 rejects invalid timestamp and random inputs", () => {
  assert.throws(() => newUuidV7(-1), RangeError);
  assert.throws(() => newUuidV7(Number.NaN), RangeError);
  assert.throws(() => newUuidV7(2 ** 48), RangeError);
  assert.throws(() => newUuidV7(1000, () => new Uint8Array(4)), TypeError);
});

test("generated IDs are unique and randomBytes validates length", () => {
  const a = newUuidV7();
  const b = newUuidV7();
  assert.notEqual(a, b);
  assert.equal(isUuidV7(a), true);
  assert.equal(randomBytes(4).length, 4);
  assert.throws(() => randomBytes(-1), RangeError);
});

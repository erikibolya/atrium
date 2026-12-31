// Recursive sanitizer for untrusted JSON payloads (run events, unknown metadata).

import { isPlainObject } from "./util.mjs";

const MAX_DEPTH = 8;
const MAX_ARRAY = 100;
const MAX_OBJECT_KEYS = 100;
const MAX_STRING = 4000;

export function sanitizeJsonValue(value, redactor, depth = 0) {
  let truncated = false;
  let secretFields = 0;

  function walk(current, level) {
    if (level > MAX_DEPTH) {
      truncated = true;
      return null;
    }
    if (current === null || typeof current === "boolean") return current;
    if (typeof current === "number") {
      if (!Number.isFinite(current)) {
        truncated = true;
        return null;
      }
      return current;
    }
    if (typeof current === "string") {
      const redacted = redactor.redactText(current);
      if (redacted.length > MAX_STRING) {
        const prefix = [...redacted.slice(0, MAX_STRING * 2)].slice(0, MAX_STRING).join("");
        if (prefix !== redacted) truncated = true;
        return prefix;
      }
      return redacted;
    }
    if (Array.isArray(current)) {
      if (current.length > MAX_ARRAY) truncated = true;
      return current.slice(0, MAX_ARRAY).map((item) => walk(item, level + 1));
    }
    if (isPlainObject(current)) {
      const keys = Object.keys(current);
      if (keys.length > MAX_OBJECT_KEYS) truncated = true;
      const entries = [];
      let included = 0;
      for (const key of keys) {
        if (included >= MAX_OBJECT_KEYS) break;
        if (redactor.isSecretFieldName(key)) {
          secretFields += 1;
          continue;
        }
        let safeKey = key;
        if (key.length > 256 || [...key].length > 128 || !/^[A-Za-z0-9_.\-\u0080-\u{10ffff}]+$/u.test(key)) {
          truncated = true;
          safeKey = `field_${included}`;
          while (Object.hasOwn(current, safeKey)) safeKey += "_";
        }
        entries.push([safeKey, walk(current[key], level + 1)]);
        included += 1;
      }
      return Object.fromEntries(entries);
    }
    return null;
  }

  const valueOut = walk(value, depth);
  for (let index = 0; index < secretFields; index += 1) {
    redactor.noteDroppedSecretField();
  }
  return { value: valueOut, truncated, secretFields };
}

// Strict structural validation helpers for legacy export fixtures.

import { scanTextForSecrets } from "./redaction.mjs";
import { isPlainObject } from "./util.mjs";

const LEGACY_ID_RE = /^[A-Za-z0-9][A-Za-z0-9._:@/-]{0,159}$/;

export function validationIssue(code, path, message) {
  return { code, path, message };
}

export function validateLegacyId(value, path, errors, label = "legacy id") {
  if (typeof value !== "string" || value.length === 0 || value.length > 160) {
    errors.push(validationIssue("invalid_legacy_id", path, `${label} must be a non-empty string up to 160 characters.`));
    return false;
  }
  if (!LEGACY_ID_RE.test(value) || value.includes("..") || value.includes("//")) {
    errors.push(validationIssue("invalid_legacy_id", path, `${label} contains unsupported characters.`));
    return false;
  }
  return true;
}

export function requireString(value, path, errors, options = {}) {
  const { min = 0, max = 100000, trim = false, allowEmpty = null } = options;
  if (typeof value !== "string") {
    errors.push(validationIssue("invalid_type", path, "Must be a string."));
    return null;
  }
  const text = trim ? value.trim() : value;
  if (allowEmpty === false && text.length === 0) {
    errors.push(validationIssue("required", path, "Must not be empty."));
    return null;
  }
  if (text.length < min) {
    errors.push(validationIssue("too_short", path, `Must be at least ${min} characters.`));
    return null;
  }
  if (text.length > max) {
    errors.push(validationIssue("too_long", path, `Must be at most ${max} characters.`));
    return null;
  }
  return text;
}

export function optionalString(value, path, errors, options = {}) {
  if (value === undefined || value === null) return null;
  return requireString(value, path, errors, options);
}

export function requireArray(value, path, errors) {
  if (!Array.isArray(value)) {
    errors.push(validationIssue("invalid_type", path, "Must be an array."));
    return [];
  }
  return value;
}

export function optionalArray(value, path, errors) {
  if (value === undefined || value === null) return [];
  return requireArray(value, path, errors);
}

export function requireObject(value, path, errors) {
  if (!isPlainObject(value)) {
    errors.push(validationIssue("invalid_type", path, "Must be an object."));
    return {};
  }
  return value;
}

export function optionalBoolean(value, path, errors) {
  if (value === undefined || value === null) return undefined;
  if (typeof value !== "boolean") {
    errors.push(validationIssue("invalid_type", path, "Must be a boolean."));
    return undefined;
  }
  return value;
}

export function optionalInteger(value, path, errors, { min = -1_000_000, max = 1_000_000 } = {}) {
  if (value === undefined || value === null) return undefined;
  if (!Number.isSafeInteger(value) || value < min || value > max) {
    errors.push(validationIssue("out_of_range", path, `Must be an integer between ${min} and ${max}.`));
    return undefined;
  }
  return value;
}

export function optionalNumber(value, path, errors, { min = -Infinity, max = Infinity, exclusiveMin = false } = {}) {
  if (value === undefined || value === null) return undefined;
  if (typeof value !== "number" || !Number.isFinite(value)) {
    errors.push(validationIssue("invalid_number", path, "Must be a finite number."));
    return undefined;
  }
  if (value < min || value > max || (exclusiveMin && value === min)) {
    errors.push(validationIssue("out_of_range", path, "Value is out of range."));
    return undefined;
  }
  return value;
}

export function normalizeEnum(value, path, errors, mapping, label) {
  if (typeof value !== "string") {
    errors.push(validationIssue("invalid_enum", path, `${label} must be a string.`));
    return null;
  }
  const normalized = value.trim().toLowerCase().replace(/[\s-]+/g, "_");
  if (!Object.prototype.hasOwnProperty.call(mapping, normalized)) {
    errors.push(validationIssue("invalid_enum", path, `Unsupported ${label}.`));
    return null;
  }
  return mapping[normalized];
}

/** Record unknown fields as warnings and drop their values (never copied into output). */
export function checkRecordFields(object, allowed, path, ctx, entity, legacyId) {
  for (const key of Object.keys(object)) {
    if (allowed.has(key)) continue;
    if (ctx.redactor.isSecretFieldName(key)) {
      ctx.redactor.noteDroppedSecretField();
      ctx.addWarning("secret_field_removed", { path: `${path}/${safeFieldName(key)}`, entity, legacy_id: legacyId });
      continue;
    }
    ctx.addWarning("unsupported_field_skipped", {
      path: `${path}/${safeFieldName(key)}`,
      entity,
      legacy_id: legacyId,
    });
  }
}

export function safeFieldName(key) {
  return /^[A-Za-z0-9_.-]{1,64}$/.test(key) && !scanTextForSecrets(key).length ? key : "(field)";
}

export function validateSchema(value, path, errors, expected) {
  if (!isPlainObject(value)) {
    errors.push(validationIssue("invalid_type", path, "Must be an object."));
    return false;
  }
  if (value.schema !== expected) {
    errors.push(validationIssue("unknown_schema", `${path}/schema`, "Unsupported legacy export schema."));
    return false;
  }
  return true;
}

export function rejectUnknownTopLevel(object, allowed, errors) {
  for (const key of Object.keys(object)) {
    if (!allowed.has(key)) {
      errors.push(validationIssue("unknown_field", `/${safeFieldName(key)}`, "Unknown top-level field in legacy export."));
    }
  }
}

// Shared conversion context: errors, warnings, redactor, deterministic ids and user mapping.

import {
  compareStrings,
  dedupeKey,
  deterministicUuidV7,
  isUuidV7,
  truncateChars,
} from "./util.mjs";
import { createRedactor } from "./redaction.mjs";
import { safeFieldName } from "./validate.mjs";

export const LIMITS = {
  maxExportBytes: 64 * 1024 * 1024,
  maxTaskTitleChars: 200,
  maxTaskTextChars: 16_000,
  maxTaskRoleChars: 64,
  maxAnnotationNoteChars: 4000,
  maxCaptureSummaryChars: 4000,
  maxKnowledgeTitleBytes: 200,
  maxKnowledgeSummaryBytes: 1024,
  maxKnowledgeBodyBytes: 8192,
};

export function createContext({ sourceSystem, sourceSchema, exportedAt, userMap }) {
  const redactor = createRedactor();
  const errors = [];
  const warnings = [];
  const warningKeys = new Set();

  function addError(code, path, message) {
    errors.push({ code, path, message });
  }

  function addWarning(code, { path = "", entity = "", legacy_id = "", detail = "" } = {}) {
    const warning = { code, entity, legacy_id, path };
    if (detail) warning.detail = detail;
    const key = JSON.stringify(warning);
    if (!warningKeys.has(key)) {
      warningKeys.add(key);
      warnings.push(warning);
    }
  }

  function id(entityKind, legacyId) {
    return deterministicUuidV7(sourceSystem, entityKind, legacyId);
  }

  function key(entityKind, legacyId) {
    return dedupeKey(sourceSystem, entityKind, legacyId);
  }

  function cleanText(value, { path = "", entity = "", legacy_id = "", maxChars = null, maxBytes = null, field = "text" } = {}) {
    let text = value === undefined || value === null ? "" : String(value);
    text = redactor.redactText(text);
    let truncated = false;
    if (maxChars !== null) {
      const result = truncateChars(text, maxChars);
      text = result.value;
      truncated = truncated || result.truncated;
    }
    if (maxBytes !== null) {
      // Keep complete UTF-8 bytes within the cap without adding a marker that could exceed it.
      const buffer = Buffer.from(text, "utf8");
      if (buffer.length > maxBytes) {
        let end = maxBytes;
        while (end > 0 && (buffer[end] & 0xc0) === 0x80) end -= 1;
        text = buffer.subarray(0, end).toString("utf8");
        truncated = true;
      }
    }
    if (truncated) {
      addWarning("text_truncated", { path, entity, legacy_id, detail: field });
    }
    return text;
  }

  const userMapIndex = {
    byLegacyId: new Map(),
    byEmail: new Map(),
  };
  if (userMap) {
    for (const entry of userMap.entries) {
      if (entry.legacy_id) userMapIndex.byLegacyId.set(entry.legacy_id, entry.account_id);
      if (entry.email) userMapIndex.byEmail.set(entry.email.toLowerCase(), entry.account_id);
    }
  }

  function mapAccount(legacyAccount) {
    if (!legacyAccount) return null;
    if (legacyAccount.id && userMapIndex.byLegacyId.has(legacyAccount.id)) {
      return userMapIndex.byLegacyId.get(legacyAccount.id);
    }
    const email = typeof legacyAccount.email === "string" ? legacyAccount.email.trim().toLowerCase() : "";
    if (email && userMapIndex.byEmail.has(email)) {
      return userMapIndex.byEmail.get(email);
    }
    return null;
  }

  return {
    sourceSystem,
    sourceSchema,
    exportedAt,
    redactor,
    errors,
    warnings,
    addError,
    addWarning,
    cleanText,
    id,
    key,
    mapAccount,
    userMap,
  };
}

/**
 * Parses and validates a user map JSON file:
 * `{ "accounts": [ { "legacy_id"?: "...", "email"?: "...", "account_id": "<uuidv7>" } ] }`.
 */
export function parseUserMap(raw) {
  const errors = [];
  const entries = [];
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    return { entries, errors: [{ code: "invalid_user_map", path: "/", message: "User map must be a JSON object." }] };
  }
  for (const key of Object.keys(raw)) {
    if (key !== "accounts") {
      errors.push({ code: "unknown_field", path: `/${safeFieldName(key)}`, message: "Unknown user map field." });
    }
  }
  if (!Array.isArray(raw.accounts)) {
    errors.push({ code: "invalid_user_map", path: "/accounts", message: "accounts must be an array." });
    return { entries, errors };
  }
  const seenLegacy = new Set();
  const seenEmail = new Set();
  raw.accounts.forEach((entry, index) => {
    const path = `/accounts/${index}`;
    if (!entry || typeof entry !== "object" || Array.isArray(entry)) {
      errors.push({ code: "invalid_user_map", path, message: "Entry must be an object." });
      return;
    }
    for (const field of Object.keys(entry)) {
      if (!["legacy_id", "email", "account_id"].includes(field)) {
        errors.push({ code: "unknown_field", path: `${path}/${safeFieldName(field)}`, message: "Unknown user map entry field." });
      }
    }
    if (!isUuidV7(entry.account_id)) {
      errors.push({ code: "invalid_account_id", path: `${path}/account_id`, message: "account_id must be a canonical UUIDv7." });
    }
    if (entry.legacy_id !== undefined) {
      if (typeof entry.legacy_id !== "string" || !entry.legacy_id.trim() || entry.legacy_id.length > 160) {
        errors.push({ code: "invalid_legacy_id", path: `${path}/legacy_id`, message: "legacy_id must be a non-empty string." });
      } else if (seenLegacy.has(entry.legacy_id)) {
        errors.push({ code: "duplicate_user_map", path: `${path}/legacy_id`, message: "Duplicate legacy_id mapping." });
      } else {
        seenLegacy.add(entry.legacy_id);
      }
    }
    if (entry.email !== undefined) {
      if (typeof entry.email !== "string" || !entry.email.includes("@") || entry.email.length > 254) {
        errors.push({ code: "invalid_email", path: `${path}/email`, message: "email must be a valid email address." });
      } else if (seenEmail.has(entry.email.trim().toLowerCase())) {
        errors.push({ code: "duplicate_user_map", path: `${path}/email`, message: "Duplicate email mapping." });
      } else {
        seenEmail.add(entry.email.trim().toLowerCase());
      }
    }
    if (entry.legacy_id === undefined && entry.email === undefined) {
      errors.push({ code: "invalid_user_map", path, message: "Entry requires legacy_id or email." });
    }
    entries.push({
      legacy_id: typeof entry.legacy_id === "string" ? entry.legacy_id : undefined,
      email: typeof entry.email === "string" ? entry.email.trim().toLowerCase() : undefined,
      account_id: entry.account_id,
    });
  });
  entries.sort((a, b) => compareStrings(a.legacy_id ?? "", b.legacy_id ?? "") || compareStrings(a.email ?? "", b.email ?? ""));
  return { entries, errors };
}

export function sortWarnings(warnings) {
  return [...warnings].sort((a, b) =>
    compareStrings(a.code, b.code) ||
    compareStrings(a.entity, b.entity) ||
    compareStrings(a.legacy_id, b.legacy_id) ||
    compareStrings(a.path, b.path) ||
    compareStrings(a.detail ?? "", b.detail ?? ""));
}

export function sortErrors(errors) {
  return [...errors].sort((a, b) =>
    compareStrings(a.path, b.path) || compareStrings(a.code, b.code) || compareStrings(a.message, b.message));
}

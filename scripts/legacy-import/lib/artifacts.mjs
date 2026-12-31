// Read-only artifact ingestion, content-addressed staging and manifest generation.
// Never follows symlinks, never emits absolute host paths and never writes to the input tree.

import { readRegular, checkedPath } from "./files.mjs";
import { parseJson } from "./json.mjs";
import { unsafeJson } from "./redaction.mjs";
import fs from "node:fs";
import path from "node:path";
import {
  sha256Hex,
  sha256Prefixed,
  storageKeyForSha256Hex,
  compareStrings,
} from "./util.mjs";

// migration/import/scan.rs accepts a subset of the general upload types.
// The CLI and server cap unique blobs together below the store's video cap.
export const MAX_BUNDLE_BYTES = 64 * 1024 * 1024;
const TEXT_MIMES = new Set(["text/plain", "application/json"]);
const CAPS_BY_MIME = {
  "image/png": 25 * 1024 * 1024,
  "image/jpeg": 25 * 1024 * 1024,
  "image/gif": 25 * 1024 * 1024,
  "image/webp": 25 * 1024 * 1024,
  "video/mp4": MAX_BUNDLE_BYTES,
  "video/webm": MAX_BUNDLE_BYTES,
  "application/json": 5 * 1024 * 1024,
  "text/plain": 5 * 1024 * 1024,
};

export function mimeCap(mime) {
  return typeof mime === "string" && Object.hasOwn(CAPS_BY_MIME, mime) ? CAPS_BY_MIME[mime] : 0;
}

const invalidPlainText = /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/;

// Match migration/import/scan.rs structure_limit before recursive redaction
// or parsing with a reviver. JSON syntax is still checked separately.
function withinJsonLimits(text) {
  let depth = 0, budget = 500_000, quoted = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quoted && ch === "\\") i++;
    else if (ch === '"') quoted = !quoted;
    else if (!quoted) {
      if (ch === "[" || ch === "{") {
        depth++;
        budget--;
      } else if (ch === "]" || ch === "}") depth--;
      else if (ch === "," || ch === ":") budget--;
      if (depth > 32 || budget < 0) return false;
    }
  }
  return true;
}

export function storedArtifactIssue(bytes, mime) {
  if (!bytes.length) return "artifact_empty";
  if (!mimeCap(mime)) return "unsupported_artifact_mime";
  if (bytes.length > mimeCap(mime)) return "artifact_too_large";
  const detected = sniffMagicMime(bytes);
  if ((detected ?? "text/plain") !== mime) return "artifact_mime_mismatch";
  if (TEXT_MIMES.has(mime)) {
    try {
      const text = decodeUtf8Strict(bytes);
      if (mime === "application/json") {
        if (!withinJsonLimits(text)) return "invalid_artifact_json";
        const parsed = parseJson(text);
        if (unsafeJson(parsed)) return "secret_detected";
        // Reject shadowed duplicate keys and alternate encodings in staged JSON.
        if (!bytes.equals(Buffer.from(`${JSON.stringify(parsed, null, 2)}\n`))) return "invalid_artifact_json";
      } else {
        if (invalidPlainText.test(text)) return "invalid_artifact_text";
        if (unsafeJson(text)) return "secret_detected";
      }
    } catch { return "invalid_artifact_text"; }
  }
  return null;
}

function normalizeSha256(value) {
  if (value === undefined || value === null) return null;
  if (typeof value !== "string") return null;
  const trimmed = value.trim().toLowerCase();
  if (/^[0-9a-f]{64}$/.test(trimmed)) return `sha256:${trimmed}`;
  if (/^sha256:[0-9a-f]{64}$/.test(trimmed)) return trimmed;
  return null;
}

export function validateRelativeArtifactPath(relativePath, pathLabel, ctx) {
  if (typeof relativePath !== "string" || relativePath.length === 0 || relativePath.length > 1024) {
    ctx.addError("invalid_artifact_path", pathLabel, "Artifact path must be a non-empty relative POSIX path.");
    return null;
  }
  if (
    relativePath.includes("\0") ||
    relativePath.startsWith("/") ||
    relativePath.endsWith("/") ||
    relativePath.includes("\\") ||
    relativePath.includes(":") ||
    relativePath.split("/").some((segment) => segment === "" || segment === "." || segment === "..")
  ) {
    ctx.addError("invalid_artifact_path", pathLabel, "Artifact path must be a safe relative POSIX path.");
    return null;
  }
  return relativePath;
}

function safeDisplayFilename(name, fallback) {
  let base = String(name ?? "").replace(/\\/g, "/").split("/").pop() ?? "";
  base = base.replace(/[^A-Za-z0-9._-]+/g, "_").replace(/^\.+/, "").slice(0, 120);
  if (!base) base = fallback.replace(/[^A-Za-z0-9._-]+/g, "_").replace(/^\.+/, "") || "artifact.bin";
  return base;
}

function sniffMagicMime(bytes) {
  if (bytes.length >= 8 && bytes.subarray(0, 8).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]))) return "image/png";
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) return "image/jpeg";
  if (bytes.length >= 6) {
    const head = bytes.subarray(0, 6).toString("latin1");
    if (head === "GIF87a" || head === "GIF89a") return "image/gif";
  }
  if (bytes.length >= 12 && bytes.subarray(0, 4).toString("latin1") === "RIFF" && bytes.subarray(8, 12).toString("latin1") === "WEBP") return "image/webp";
  if (bytes.length >= 5 && bytes.subarray(0, 5).toString("latin1") === "%PDF-") return "application/pdf";
  if (bytes.length >= 12 && bytes.subarray(4, 8).toString("latin1") === "ftyp") return "video/mp4";
  if (bytes.length >= 4 && bytes[0] === 0x1a && bytes[1] === 0x45 && bytes[2] === 0xdf && bytes[3] === 0xa3) return "video/webm";
  if (bytes.length > CAPS_BY_MIME["text/plain"]) return null;
  const text = bytes.toString("utf8");
  const trimmed = text.replace(/^[\p{White_Space}\ufeff]+/u, "");
  if (trimmed.startsWith("{") || trimmed.startsWith("[")) {
    try {
      JSON.parse(text);
      return "application/json";
    } catch {
      // fall through to text detection
    }
  }
  // Match detect_upload_mime even when active content is labelled plain text.
  // 2048 Unicode scalars can occupy up to 4096 UTF-16 code units.
  const lower = [...trimmed.slice(0, 4096)].slice(0, 2048).join("").toLowerCase();
  if (lower.startsWith("<svg") || (lower.startsWith("<?xml") && lower.includes("<svg"))) return "image/svg+xml";
  if (/^<(?:!doctype html|html|head|body)/.test(lower)) return "text/html";
  if (!lower.startsWith("{") && lower.includes("{") && lower.includes("}") && lower.includes(":") &&
      !trimmed.includes("<")) return "text/css";
  return null;
}

function decodeUtf8Strict(bytes) {
  const decoder = new TextDecoder("utf-8", { fatal: true });
  return decoder.decode(bytes);
}

function redactJsonStructure(value, redactor) {
  if (value === null || typeof value === "boolean" || typeof value === "number") return value;
  if (typeof value === "string") return redactor.redactText(value);
  if (Array.isArray(value)) return value.map((item) => redactJsonStructure(item, redactor));
  if (value && typeof value === "object") {
    const out = Object.create(null);
    for (const key of Object.keys(value)) {
      if (redactor.isSecretFieldName(key)) {
        redactor.noteDroppedSecretField();
        continue;
      }
      out[key] = redactJsonStructure(value[key], redactor);
    }
    return out;
  }
  return null;
}

function classifyMime(bytes, declared, ctx, pathLabel) {
  const normalizedDeclared = typeof declared === "string" ? declared.trim().toLowerCase() : "";
  let declaredMime = normalizedDeclared || null;
  if (declaredMime === "text/markdown") declaredMime = "text/plain";
  const detected = sniffMagicMime(bytes);
  if (detected && declaredMime && declaredMime !== detected) {
    ctx.addError("artifact_mime_mismatch", pathLabel, "Declared MIME does not match artifact bytes.");
    return null;
  }
  let mime = detected ?? declaredMime;
  if (!mime) {
    try {
      decodeUtf8Strict(bytes);
      mime = "text/plain";
    } catch {
      ctx.addError("unsupported_artifact_mime", pathLabel, "Artifact MIME cannot be determined.");
      return null;
    }
  }
  if (!mimeCap(mime) || (!detected && !TEXT_MIMES.has(mime))) {
    ctx.addError("unsupported_artifact_mime", pathLabel, "Artifact MIME is unsupported for legacy import.");
    return null;
  }
  return mime;
}

export function createArtifactStore({ artifactRoot, ctx }) {
  const entries = new Map();
  const blobs = new Map();
  let resolvedRoot = null;
  let totalBytes = 0;

  function ensureRoot(pathLabel) {
    if (resolvedRoot) return resolvedRoot;
    try {
      artifactRoot = checkedPath(artifactRoot);
      const stat = fs.lstatSync(artifactRoot);
      if (!stat.isDirectory() || stat.isSymbolicLink()) {
        ctx.addError("artifact_root_invalid", pathLabel, "Artifact root must be a real directory.");
        return null;
      }
      resolvedRoot = fs.realpathSync(artifactRoot);
      return resolvedRoot;
    } catch {
      ctx.addError("artifact_root_missing", pathLabel, "Artifact root directory is missing or unreadable.");
      return null;
    }
  }

  function readSourceArtifact(relativePath, pathLabel) {
    const safe = validateRelativeArtifactPath(relativePath, pathLabel, ctx);
    if (!safe) return null;
    const root = ensureRoot(pathLabel);
    if (!root) return null;
    let current = root;
    const segments = safe.split("/");
    for (let index = 0; index < segments.length; index += 1) {
      current = path.join(current, segments[index]);
      let stat;
      try {
        stat = fs.lstatSync(current);
      } catch {
        ctx.addError("artifact_missing", pathLabel, "Referenced artifact file is missing.");
        return null;
      }
      if (stat.isSymbolicLink()) {
        ctx.addError("artifact_symlink_rejected", pathLabel, "Symlinks are not allowed in artifact sources.");
        return null;
      }
      if (index < segments.length - 1 && !stat.isDirectory()) {
        ctx.addError("artifact_missing", pathLabel, "Referenced artifact directory is missing.");
        return null;
      }
      if (index === segments.length - 1 && !stat.isFile()) {
        ctx.addError("artifact_not_regular_file", pathLabel, "Referenced artifact must be a regular file.");
        return null;
      }
    }
    const real = fs.realpathSync(current);
    if (!real.startsWith(root + path.sep)) {
      ctx.addError("artifact_path_escape", pathLabel, "Artifact path escapes the configured root.");
      return null;
    }
    return { realPath: real, relativePath: safe };
  }

  function stageStoredBytes({ legacyId, entityKind = "artifact", projectId, taskId, runId, captureId, roundId, kind, filename, mime, bytes }) {
    const payloadEntityKind = entityKind;
    const dedupe = ctx.key(payloadEntityKind, legacyId);
    if (entries.has(dedupe)) {
      ctx.addError("duplicate_artifact_id", "", "Duplicate legacy artifact identifier.");
      return null;
    }
    const issue = storedArtifactIssue(bytes, mime);
    if (issue) {
      ctx.addError(issue, "/artifacts", "Stored artifact failed content validation.");
      return null;
    }
    const hex = sha256Hex(bytes);
    const storageKey = storageKeyForSha256Hex(hex);
    if (!blobs.has(storageKey)) {
      totalBytes += bytes.length;
      if (totalBytes > MAX_BUNDLE_BYTES) {
        ctx.addError("artifact_too_large", "/artifacts", "Bundle exceeds the aggregate artifact limit.");
        return null;
      }
      blobs.set(storageKey, bytes);
    }
    const entry = {
      id: ctx.id(payloadEntityKind, legacyId),
      legacy_id: legacyId,
      dedupe_key: dedupe,
      project_id: projectId,
      ...(taskId ? { task_id: taskId } : {}),
      ...(runId ? { run_id: runId } : {}),
      ...(captureId ? { capture_id: captureId } : {}),
      ...(roundId ? { round_id: roundId } : {}),
      kind,
      filename: safeDisplayFilename(filename, `${kind || "artifact"}.bin`),
      mime,
      size_bytes: bytes.length,
      sha256: `sha256:${hex}`,
      storage_key: storageKey,
    };
    entries.set(dedupe, entry);
    return entry;
  }

  return {
    addFromFile(spec) {
      const pathLabel = spec.pathLabel;
      const loaded = readSourceArtifact(spec.relativePath, pathLabel);
      if (!loaded) return null;
      let raw;
      try {
        const declared = typeof spec.mime === "string" ? spec.mime.trim().toLowerCase() : "";
        raw = readRegular(loaded.realPath, mimeCap(declared) || MAX_BUNDLE_BYTES);
      } catch (error) {
        if (error instanceof RangeError) {
          ctx.addError("artifact_too_large", pathLabel, "Referenced artifact exceeds the Atrium size cap.");
          return null;
        }
        ctx.addError("artifact_unreadable", pathLabel, "Referenced artifact could not be read.");
        return null;
      }
      if (raw.length === 0) {
        ctx.addError("artifact_empty", pathLabel, "Referenced artifact is empty.");
        return null;
      }
      const mime = classifyMime(raw, spec.mime, ctx, pathLabel);
      if (!mime) return null;
      const cap = mimeCap(mime);
      if (raw.length > cap) {
        ctx.addError("artifact_too_large", pathLabel, "Referenced artifact exceeds the Atrium size cap.");
        return null;
      }
      const expectedSha = normalizeSha256(spec.expectedSha256);
      if (spec.expectedSha256 !== undefined && spec.expectedSha256 !== null && !expectedSha) {
        ctx.addError("invalid_artifact_hash", pathLabel, "Expected sha256 must be sha256:<64 hex>.");
        return null;
      }
      if (expectedSha && expectedSha !== sha256Prefixed(raw)) {
        ctx.addError("artifact_hash_mismatch", pathLabel, "Artifact bytes do not match the declared sha256.");
        return null;
      }
      if (spec.expectedSize !== undefined && spec.expectedSize !== null && spec.expectedSize !== raw.length) {
        ctx.addError("artifact_hash_mismatch", pathLabel, "Artifact bytes do not match the declared size.");
        return null;
      }
      let stored = raw;
      if (TEXT_MIMES.has(mime)) {
        let text;
        try {
          text = decodeUtf8Strict(raw);
        } catch {
          ctx.addError("artifact_invalid_utf8", pathLabel, "Text artifact is not valid UTF-8.");
          return null;
        }
        let redacted;
        if (mime === "application/json") {
          if (!withinJsonLimits(text)) {
            ctx.addError("invalid_artifact_json", pathLabel, "JSON artifact exceeds migration structure limits.");
            return null;
          }
          let parsed;
          try {
            parsed = parseJson(text);
          } catch {
            ctx.addError("invalid_artifact_json", pathLabel, "Artifact contains invalid JSON or an unsupported number.");
            return null;
          }
          const sanitized = redactJsonStructure(parsed, ctx.redactor);
          redacted = `${JSON.stringify(sanitized, null, 2)}\n`;
        } else {
          if (invalidPlainText.test(text)) {
            ctx.addError("invalid_artifact_text", pathLabel, "Text artifact contains unsupported control characters.");
            return null;
          }
          redacted = ctx.redactor.redactText(text);
        }
        if (redacted !== text) {
          ctx.addWarning("artifact_text_redacted", {
            entity: "artifact",
            legacy_id: spec.legacyId,
            path: pathLabel,
          });
        }
        stored = Buffer.from(redacted, "utf8");
      }
      return stageStoredBytes({
        ...spec,
        filename: spec.filename ?? path.basename(loaded.relativePath),
        mime,
        bytes: stored,
      });
    },

    addInlineText(spec) {
      if (spec.text === "") {
        ctx.addWarning("empty_inline_artifact_skipped", {
          entity: "artifact", legacy_id: spec.legacyId, path: spec.pathLabel,
        });
        return null;
      }
      if (invalidPlainText.test(spec.text)) {
        ctx.addError("invalid_artifact_text", spec.pathLabel, "Inline text contains unsupported control characters.");
        return null;
      }
      const redacted = ctx.redactor.redactText(spec.text ?? "");
      const bytes = Buffer.from(redacted, "utf8");
      if (bytes.length > mimeCap("text/plain")) {
        ctx.addError("artifact_too_large", spec.pathLabel ?? "", "Inline text artifact exceeds the size cap.");
        return null;
      }
      const mime = classifyMime(bytes, spec.mime ?? "text/plain", ctx, spec.pathLabel ?? "");
      if (!mime) return null;
      return stageStoredBytes({
        legacyId: spec.legacyId,
        entityKind: "artifact",
        projectId: spec.projectId,
        taskId: spec.taskId,
        runId: spec.runId,
        captureId: spec.captureId,
        roundId: spec.roundId,
        kind: spec.kind,
        filename: spec.filename,
        mime,
        bytes,
      });
    },

    entries() {
      return [...entries.values()].sort((a, b) => compareStrings(a.id, b.id));
    },

    manifest() {
      const artifactEntries = this.entries();
      const blobEntries = [...blobs.entries()]
        .map(([storageKey, bytes]) => ({
          storage_key: storageKey,
          path: `artifacts/${storageKey}`,
          sha256: sha256Prefixed(bytes),
          size_bytes: bytes.length,
        }))
        .sort((a, b) => compareStrings(a.storage_key, b.storage_key));
      return {
        schema: "atrium.legacy-import.artifact-manifest.v1",
        source_system: ctx.sourceSystem,
        source_schema: ctx.sourceSchema,
        source_exported_at: ctx.exportedAt,
        blobs: blobEntries,
        artifacts: artifactEntries,
        counts: {
          artifacts: artifactEntries.length,
          blobs: blobEntries.length,
          total_bytes: blobEntries.reduce((sum, blob) => sum + blob.size_bytes, 0),
        },
      };
    },

    blobs() {
      return new Map(blobs);
    },
  };
}

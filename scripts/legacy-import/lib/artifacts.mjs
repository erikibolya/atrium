// Read-only artifact ingestion, content-addressed staging and manifest generation.
// Never follows symlinks, never emits absolute host paths and never writes to the input tree.

import fs from "node:fs";
import path from "node:path";
import {
  sha256Hex,
  sha256Prefixed,
  storageKeyForSha256Hex,
  compareStrings,
} from "./util.mjs";

const ALLOWED_MIMES = new Set([
  "image/png",
  "image/jpeg",
  "image/gif",
  "image/webp",
  "image/svg+xml",
  "video/mp4",
  "video/webm",
  "application/json",
  "application/pdf",
  "text/html",
  "text/css",
  "text/plain",
]);

const TEXT_MIMES = new Set([
  "text/plain",
  "text/html",
  "text/css",
  "application/json",
  "image/svg+xml",
]);

const CAPS_BY_MIME = {
  "video/mp4": 500 * 1024 * 1024,
  "video/webm": 500 * 1024 * 1024,
  "application/json": 5 * 1024 * 1024,
  "text/plain": 5 * 1024 * 1024,
  "text/html": 25 * 1024 * 1024,
  "text/css": 5 * 1024 * 1024,
  "image/svg+xml": 25 * 1024 * 1024,
};

const DEFAULT_CAP = 25 * 1024 * 1024;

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
  if (!base) base = fallback;
  return base;
}

function sniffMagicMime(bytes) {
  if (bytes.length >= 8 && bytes.subarray(0, 8).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]))) return "image/png";
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) return "image/jpeg";
  if (bytes.length >= 6) {
    const head = bytes.subarray(0, 6).toString("ascii");
    if (head === "GIF87a" || head === "GIF89a") return "image/gif";
  }
  if (bytes.length >= 12 && bytes.subarray(0, 4).toString("ascii") === "RIFF" && bytes.subarray(8, 12).toString("ascii") === "WEBP") return "image/webp";
  if (bytes.length >= 5 && bytes.subarray(0, 5).toString("ascii") === "%PDF-") return "application/pdf";
  if (bytes.length >= 12 && bytes.subarray(4, 8).toString("ascii") === "ftyp") return "video/mp4";
  if (bytes.length >= 4 && bytes[0] === 0x1a && bytes[1] === 0x45 && bytes[2] === 0xdf && bytes[3] === 0xa3) return "video/webm";
  const trimmed = bytes.subarray(0, Math.min(bytes.length, 512)).toString("utf8").trimStart();
  if (trimmed.startsWith("{") || trimmed.startsWith("[")) {
    try {
      JSON.parse(bytes.toString("utf8"));
      return "application/json";
    } catch {
      // fall through to text detection
    }
  }
  if (trimmed.toLowerCase().startsWith("<svg")) return "image/svg+xml";
  if (trimmed.startsWith("<!doctype html") || trimmed.startsWith("<!DOCTYPE html")) return "text/html";
  return null;
}

function decodeUtf8Strict(bytes) {
  const decoder = new TextDecoder("utf-8", { fatal: true });
  return decoder.decode(bytes);
}

function redactJsonStructure(value, redactor, depth = 0) {
  if (depth > 64) return null;
  if (value === null || typeof value === "boolean" || typeof value === "number") return value;
  if (typeof value === "string") return redactor.redactText(value);
  if (Array.isArray(value)) return value.map((item) => redactJsonStructure(item, redactor, depth + 1));
  if (value && typeof value === "object") {
    const out = {};
    for (const key of Object.keys(value)) {
      if (redactor.isSecretFieldName(key)) {
        redactor.noteDroppedSecretField();
        continue;
      }
      out[key] = redactJsonStructure(value[key], redactor, depth + 1);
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
  if (!ALLOWED_MIMES.has(mime)) {
    ctx.addError("unsupported_artifact_mime", pathLabel, "Artifact MIME is not in the Atrium allowlist.");
    return null;
  }
  return mime;
}

export function createArtifactStore({ artifactRoot, ctx }) {
  const entries = new Map();
  const blobs = new Map();
  let resolvedRoot = null;

  function ensureRoot(pathLabel) {
    if (resolvedRoot) return resolvedRoot;
    try {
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
    const hex = sha256Hex(bytes);
    const storageKey = storageKeyForSha256Hex(hex);
    if (!blobs.has(storageKey)) {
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
        raw = fs.readFileSync(loaded.realPath);
      } catch {
        ctx.addError("artifact_unreadable", pathLabel, "Referenced artifact could not be read.");
        return null;
      }
      if (raw.length === 0) {
        ctx.addError("artifact_empty", pathLabel, "Referenced artifact is empty.");
        return null;
      }
      const mime = classifyMime(raw, spec.mime, ctx, pathLabel);
      if (!mime) return null;
      const cap = CAPS_BY_MIME[mime] ?? DEFAULT_CAP;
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
          let parsed;
          try {
            parsed = JSON.parse(text);
          } catch {
            ctx.addError("invalid_artifact_json", pathLabel, "JSON artifact is not valid JSON.");
            return null;
          }
          const sanitized = redactJsonStructure(parsed, ctx.redactor);
          redacted = `${JSON.stringify(sanitized, null, 2)}\n`;
        } else {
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
      const redacted = ctx.redactor.redactText(spec.text ?? "");
      const bytes = Buffer.from(redacted, "utf8");
      if (bytes.length > 5 * 1024 * 1024) {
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

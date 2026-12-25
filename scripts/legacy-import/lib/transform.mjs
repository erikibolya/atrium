// Input loading, converter dispatch and deterministic output assembly.

import fs from "node:fs";
import path from "node:path";
import { stableJson, sha256Prefixed, compareStrings } from "./util.mjs";
import { LIMITS, parseUserMap, sortErrors } from "./context.mjs";
import { scanTextForSecrets } from "./redaction.mjs";
import { convertAgentAtrium } from "./agentatrium.mjs";
import { convertRedline } from "./redline.mjs";

export const PAYLOAD_SCHEMA = "atrium.legacy-import.payload.v1";
export const MANIFEST_SCHEMA = "atrium.legacy-import.artifact-manifest.v1";
export const PLAN_SCHEMA = "atrium.legacy-import.plan.v1";

const OUTPUT_FILES = {
  payload: "import-payload.json",
  manifest: "artifact-manifest.json",
  plan: "import-plan.json",
};

export { OUTPUT_FILES };

export function loadJsonFile(filePath, label = "input") {
  let stat;
  try {
    stat = fs.lstatSync(filePath);
  } catch {
    return { ok: false, errors: [{ code: "input_missing", path: "/", message: `${label} file is missing.` }] };
  }
  if (stat.isSymbolicLink() || !stat.isFile()) {
    return { ok: false, errors: [{ code: "input_invalid", path: "/", message: `${label} must be a regular file.` }] };
  }
  if (stat.size > LIMITS.maxExportBytes) {
    return { ok: false, errors: [{ code: "input_too_large", path: "/", message: `${label} exceeds the size cap.` }] };
  }
  let text;
  try {
    text = fs.readFileSync(filePath, "utf8");
  } catch {
    return { ok: false, errors: [{ code: "input_unreadable", path: "/", message: `${label} could not be read.` }] };
  }
  try {
    return { ok: true, value: JSON.parse(text) };
  } catch {
    return { ok: false, errors: [{ code: "invalid_json", path: "/", message: `${label} is not valid JSON.` }] };
  }
}

export function resolveInput(inputPath) {
  let stat;
  try {
    stat = fs.lstatSync(inputPath);
  } catch {
    return { ok: false, errors: [{ code: "input_missing", path: "/", message: "Input path is missing." }] };
  }
  if (stat.isSymbolicLink()) {
    return { ok: false, errors: [{ code: "input_invalid", path: "/", message: "Input path must not be a symlink." }] };
  }
  if (stat.isDirectory()) {
    const exportPath = path.join(inputPath, "export.json");
    let exportStat;
    try {
      exportStat = fs.lstatSync(exportPath);
    } catch {
      return { ok: false, errors: [{ code: "input_missing", path: "/", message: "Input directory has no export.json." }] };
    }
    if (exportStat.isSymbolicLink() || !exportStat.isFile()) {
      return { ok: false, errors: [{ code: "input_invalid", path: "/", message: "export.json must be a regular file." }] };
    }
    return {
      ok: true,
      jsonPath: exportPath,
      defaultArtifactRoot: path.join(inputPath, "artifacts"),
      inputKind: "directory",
    };
  }
  if (stat.isFile()) {
    return {
      ok: true,
      jsonPath: inputPath,
      defaultArtifactRoot: path.join(path.dirname(inputPath), "artifacts"),
      inputKind: "file",
    };
  }
  return { ok: false, errors: [{ code: "input_invalid", path: "/", message: "Input must be a file or directory." }] };
}

export function loadUserMapFile(filePath) {
  const loaded = loadJsonFile(filePath, "user map");
  if (!loaded.ok) return loaded;
  const parsed = parseUserMap(loaded.value);
  if (parsed.errors.length > 0) return { ok: false, errors: parsed.errors };
  return { ok: true, userMap: parsed };
}

export function convertRaw(rawExport, options = {}) {
  const errors = [];
  if (options.activateKnowledge && !options.ownerApprovalLabel) {
    errors.push({
      code: "owner_approval_required",
      path: "/options/activate_knowledge",
      message: "Activating imported knowledge requires an explicit owner approval label.",
    });
    return { ok: false, errors: sortErrors(errors), warnings: [], redactions: {} };
  }
  if (!options.activateKnowledge && options.ownerApprovalLabel) {
    errors.push({
      code: "invalid_options",
      path: "/options/owner_approval",
      message: "owner approval requires --activate-knowledge.",
    });
    return { ok: false, errors: sortErrors(errors), warnings: [], redactions: {} };
  }
  if (!rawExport || typeof rawExport !== "object" || Array.isArray(rawExport)) {
    return {
      ok: false,
      errors: [{ code: "invalid_type", path: "/", message: "Legacy export must be a JSON object." }],
      warnings: [],
      redactions: {},
    };
  }
  if (rawExport.schema === "atrium.legacy.agentatrium.export.v1") {
    return convertAgentAtrium(rawExport, options);
  }
  if (rawExport.schema === "atrium.legacy.redline.export.v1") {
    return convertRedline(rawExport, options);
  }
  return {
    ok: false,
    errors: [{ code: "unknown_schema", path: "/schema", message: "Unsupported legacy export schema." }],
    warnings: [],
    redactions: {},
  };
}

function scanOutputsForSecrets(namedTexts) {
  const hits = [];
  for (const [name, text] of namedTexts) {
    for (const kind of scanTextForSecrets(text)) {
      hits.push({ name, kind });
    }
  }
  return hits;
}

export function buildOutputs(converted) {
  if (!converted.ok) return converted;
  const payloadText = stableJson(converted.payload);
  const manifestText = stableJson(converted.manifest);
  const secretHits = scanOutputsForSecrets([
    ["import-payload.json", payloadText],
    ["artifact-manifest.json", manifestText],
  ]);
  if (secretHits.length > 0) {
    return {
      ok: false,
      errors: [{ code: "redaction_failure", path: "/", message: "Generated output still matched a secret pattern." }],
      warnings: converted.warnings,
      redactions: converted.redactions,
    };
  }
  const payloadBytes = Buffer.from(payloadText, "utf8");
  const manifestBytes = Buffer.from(manifestText, "utf8");
  const outputs = {
    payload_file: OUTPUT_FILES.payload,
    artifact_manifest_file: OUTPUT_FILES.manifest,
    plan_file: OUTPUT_FILES.plan,
    payload_sha256: sha256Prefixed(payloadBytes),
    artifact_manifest_sha256: sha256Prefixed(manifestBytes),
  };
  const plan = {
    schema: PLAN_SCHEMA,
    source_system: converted.sourceSystem,
    source_schema: converted.sourceSchema,
    source_exported_at: converted.sourceExportedAt,
    deterministic: true,
    import_format: {
      payload_schema: PAYLOAD_SCHEMA,
      artifact_manifest_schema: MANIFEST_SCHEMA,
    },
    options: converted.optionsSummary,
    counts: converted.counts,
    redactions: converted.redactions,
    warnings: converted.warnings,
    id_map: converted.idMap,
    outputs,
  };
  const planText = stableJson(plan);
  const planSecretHits = scanOutputsForSecrets([["import-plan.json", planText]]);
  if (planSecretHits.length > 0) {
    return {
      ok: false,
      errors: [{ code: "redaction_failure", path: "/", message: "Generated report still matched a secret pattern." }],
      warnings: converted.warnings,
      redactions: converted.redactions,
    };
  }
  const planBytes = Buffer.from(planText, "utf8");
  return {
    ok: true,
    payload: converted.payload,
    manifest: converted.manifest,
    plan,
    payloadText,
    manifestText,
    planText,
    payloadBytes,
    manifestBytes,
    planBytes,
    blobs: converted.blobs,
    counts: converted.counts,
    warnings: converted.warnings,
    redactions: converted.redactions,
    outputs,
  };
}

export function convertInput({ inputPath, artifactRoot, userMap, activateKnowledge, ownerApprovalLabel }) {
  const resolved = resolveInput(inputPath);
  if (!resolved.ok) return resolved;
  const loaded = loadJsonFile(resolved.jsonPath, "legacy export");
  if (!loaded.ok) return loaded;
  const converted = convertRaw(loaded.value, {
    artifactRoot: artifactRoot ?? resolved.defaultArtifactRoot,
    userMap: userMap ?? null,
    activateKnowledge: Boolean(activateKnowledge),
    ownerApprovalLabel: ownerApprovalLabel ?? "",
  });
  return buildOutputs(converted);
}

export function writeOutputs(outDir, converted) {
  if (!converted.ok) return converted;
  let existing = null;
  try {
    existing = fs.lstatSync(outDir);
  } catch {
    existing = null;
  }
  if (existing) {
    if (existing.isSymbolicLink() || !existing.isDirectory()) {
      return { ok: false, errors: [{ code: "output_invalid", path: "/", message: "Output path must be a new or empty directory." }] };
    }
    if (fs.readdirSync(outDir).length > 0) {
      return { ok: false, errors: [{ code: "output_not_empty", path: "/", message: "Output directory must be empty." }] };
    }
  }
  const parent = path.dirname(path.resolve(outDir));
  const tmpDir = path.join(parent, `${path.basename(outDir)}.tmp-legacy-import`);
  try {
    if (fs.existsSync(tmpDir)) {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
    fs.mkdirSync(tmpDir, { recursive: true });
    fs.mkdirSync(path.join(tmpDir, "artifacts"), { recursive: true });
    const blobEntries = converted.manifest.blobs;
    for (const blob of blobEntries) {
      const bytes = converted.blobs.get(blob.storage_key);
      if (!bytes) {
        throw new Error("missing staged blob");
      }
      const target = path.join(tmpDir, ...blob.path.split("/"));
      fs.mkdirSync(path.dirname(target), { recursive: true });
      fs.writeFileSync(target, bytes, { flag: "wx", mode: 0o600 });
    }
    fs.writeFileSync(path.join(tmpDir, OUTPUT_FILES.payload), converted.payloadBytes, { mode: 0o600 });
    fs.writeFileSync(path.join(tmpDir, OUTPUT_FILES.manifest), converted.manifestBytes, { mode: 0o600 });
    fs.writeFileSync(path.join(tmpDir, OUTPUT_FILES.plan), converted.planBytes, { mode: 0o600 });
    if (existing) {
      fs.rmdirSync(outDir);
    }
    fs.renameSync(tmpDir, path.resolve(outDir));
    return { ok: true };
  } catch {
    try {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    } catch {
      // best effort cleanup of our temp directory only
    }
    return { ok: false, errors: [{ code: "output_write_failed", path: "/", message: "Could not write output directory." }] };
  }
}

export function sortManifestArtifacts(artifacts) {
  return [...artifacts].sort((a, b) => compareStrings(a.id, b.id));
}

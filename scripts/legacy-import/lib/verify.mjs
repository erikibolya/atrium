// Independent verification of a legacy import output directory: counts, hashes, manifests and
// optional deterministic re-conversion from the source export.

import fs from "node:fs";
import path from "node:path";
import { sha256Hex, sha256Prefixed, compareStrings } from "./util.mjs";
import { sortErrors } from "./context.mjs";
import { scanTextForSecrets } from "./redaction.mjs";
import { loadJsonFile, convertInput, OUTPUT_FILES, PAYLOAD_SCHEMA, MANIFEST_SCHEMA, PLAN_SCHEMA } from "./transform.mjs";

function verifySafeArtifactPath(relativePath) {
  if (typeof relativePath !== "string" || relativePath.includes("\0") || relativePath.includes("\\") || relativePath.startsWith("/")) {
    return false;
  }
  return relativePath.split("/").every((segment) => segment !== "" && segment !== "." && segment !== ".." && !segment.includes(":"));
}

function walkRegularFiles(root, errors) {
  const files = [];
  function walk(current, relative) {
    let entries;
    try {
      entries = fs.readdirSync(current, { withFileTypes: true });
    } catch {
      errors.push({ code: "artifact_dir_unreadable", path: `/artifacts/${relative}`, message: "Artifact directory could not be read." });
      return;
    }
    for (const entry of entries) {
      const full = path.join(current, entry.name);
      const rel = relative ? `${relative}/${entry.name}` : entry.name;
      let stat;
      try {
        stat = fs.lstatSync(full);
      } catch {
        errors.push({ code: "artifact_unreadable", path: `/artifacts/${rel}`, message: "Artifact entry could not be read." });
        continue;
      }
      if (stat.isSymbolicLink()) {
        errors.push({ code: "artifact_symlink_rejected", path: `/artifacts/${rel}`, message: "Symlinks are not allowed in output artifacts." });
        continue;
      }
      if (stat.isDirectory()) {
        walk(full, rel);
      } else if (stat.isFile()) {
        files.push(rel);
      } else {
        errors.push({ code: "artifact_not_regular_file", path: `/artifacts/${rel}`, message: "Output artifact must be a regular file." });
      }
    }
  }
  walk(path.join(root, "artifacts"), "");
  return files;
}

export function verifyDirectory(dir, options = {}) {
  const errors = [];
  let dirStat;
  try {
    dirStat = fs.lstatSync(dir);
  } catch {
    return { ok: false, verified: false, errors: [{ code: "output_missing", path: "/", message: "Output directory is missing." }] };
  }
  if (dirStat.isSymbolicLink() || !dirStat.isDirectory()) {
    return { ok: false, verified: false, errors: [{ code: "output_invalid", path: "/", message: "Output directory must be a real directory." }] };
  }

  const planFile = loadJsonFile(path.join(dir, OUTPUT_FILES.plan), "import plan");
  const payloadFile = loadJsonFile(path.join(dir, OUTPUT_FILES.payload), "import payload");
  const manifestFile = loadJsonFile(path.join(dir, OUTPUT_FILES.manifest), "artifact manifest");
  for (const file of [planFile, payloadFile, manifestFile]) {
    if (!file.ok) errors.push(...file.errors);
  }
  if (errors.length > 0) {
    return { ok: false, verified: false, errors: sortErrors(errors) };
  }
  const plan = planFile.value;
  const payload = payloadFile.value;
  const manifest = manifestFile.value;
  if (!plan || typeof plan !== "object" || Array.isArray(plan) || plan.schema !== PLAN_SCHEMA) {
    errors.push({ code: "invalid_plan_schema", path: `/${OUTPUT_FILES.plan}`, message: "Import plan schema is invalid." });
  }
  if (!payload || typeof payload !== "object" || Array.isArray(payload) || payload.schema !== PAYLOAD_SCHEMA) {
    errors.push({ code: "invalid_payload_schema", path: `/${OUTPUT_FILES.payload}`, message: "Import payload schema is invalid." });
  }
  if (!manifest || typeof manifest !== "object" || Array.isArray(manifest) || manifest.schema !== MANIFEST_SCHEMA) {
    errors.push({ code: "invalid_manifest_schema", path: `/${OUTPUT_FILES.manifest}`, message: "Artifact manifest schema is invalid." });
  }
  if (errors.length > 0) {
    return { ok: false, verified: false, errors: sortErrors(errors) };
  }

  // Cross-file source identity.
  for (const field of ["source_system", "source_schema", "source_exported_at"]) {
    if (plan[field] !== payload[field] || plan[field] !== manifest[field]) {
      errors.push({ code: "source_mismatch", path: `/${field}`, message: "Source identity differs between output files." });
    }
  }
  if (plan.deterministic !== true) {
    errors.push({ code: "invalid_plan_schema", path: "/deterministic", message: "Plan must be deterministic." });
  }

  const payloadBytes = fs.readFileSync(path.join(dir, OUTPUT_FILES.payload));
  const manifestBytes = fs.readFileSync(path.join(dir, OUTPUT_FILES.manifest));
  const planBytes = fs.readFileSync(path.join(dir, OUTPUT_FILES.plan));

  const expectedPayloadHash = plan.outputs?.payload_sha256;
  const expectedManifestHash = plan.outputs?.artifact_manifest_sha256;
  const actualPayloadHash = sha256Prefixed(payloadBytes);
  const actualManifestHash = sha256Prefixed(manifestBytes);
  if (expectedPayloadHash !== actualPayloadHash) {
    errors.push({ code: "payload_hash_mismatch", path: `/${OUTPUT_FILES.payload}`, message: "Payload bytes do not match the plan hash." });
  }
  if (expectedManifestHash !== actualManifestHash) {
    errors.push({ code: "manifest_hash_mismatch", path: `/${OUTPUT_FILES.manifest}`, message: "Artifact manifest bytes do not match the plan hash." });
  }
  if (plan.outputs?.payload_file !== OUTPUT_FILES.payload || plan.outputs?.artifact_manifest_file !== OUTPUT_FILES.manifest || plan.outputs?.plan_file !== OUTPUT_FILES.plan) {
    errors.push({ code: "invalid_plan_schema", path: "/outputs", message: "Plan output file names are invalid." });
  }

  for (const [name, text] of [
    [OUTPUT_FILES.payload, payloadBytes.toString("utf8")],
    [OUTPUT_FILES.manifest, manifestBytes.toString("utf8")],
    [OUTPUT_FILES.plan, planBytes.toString("utf8")],
  ]) {
    const hits = scanTextForSecrets(text);
    if (hits.length > 0) {
      errors.push({ code: "secret_detected", path: `/${name}`, message: "Output still matches a secret pattern." });
    }
  }

  // Payload structure and counts.
  const arrays = ["accounts", "projects", "memberships", "goals", "tasks", "runs", "run_events", "knowledge_documents", "design_studies", "captures", "rounds", "annotations", "artifacts"];
  const arrayCounts = {};
  for (const name of arrays) {
    if (!Array.isArray(payload[name])) {
      errors.push({ code: "invalid_payload_schema", path: `/${name}`, message: "Payload collection must be an array." });
      arrayCounts[name] = 0;
    } else {
      arrayCounts[name] = payload[name].length;
    }
  }
  const importedCounts = plan.counts?.import ?? {};
  const expectCount = (name, actual) => {
    if (importedCounts[name] !== actual) {
      errors.push({ code: "count_mismatch", path: `/counts/import/${name}`, message: `Expected ${name} count does not match payload.` });
    }
  };
  if (errors.every((error) => error.code !== "invalid_payload_schema")) {
    expectCount("projects", arrayCounts.projects);
    expectCount("tasks", arrayCounts.tasks);
    expectCount("goals", arrayCounts.goals);
    expectCount("runs", arrayCounts.runs);
    expectCount("run_events", arrayCounts.run_events);
    expectCount("design_studies", arrayCounts.design_studies);
    expectCount("captures", arrayCounts.captures);
    expectCount("rounds", arrayCounts.rounds);
    expectCount("annotations", arrayCounts.annotations);
    expectCount("artifacts", arrayCounts.artifacts);
    const accountMapped = payload.accounts.filter((account) => account?.status === "mapped").length;
    const accountUnmapped = payload.accounts.filter((account) => account?.status !== "mapped").length;
    if (importedCounts.accounts?.mapped !== accountMapped || importedCounts.accounts?.unmapped !== accountUnmapped) {
      errors.push({ code: "count_mismatch", path: "/counts/import/accounts", message: "Account mapping counts do not match payload." });
    }
    if (importedCounts.memberships?.mapped !== arrayCounts.memberships) {
      errors.push({ code: "count_mismatch", path: "/counts/import/memberships", message: "Membership counts do not match payload." });
    }
    const knowledgeProposed = payload.knowledge_documents.filter((doc) => doc?.status === "proposed").length;
    const knowledgeActive = payload.knowledge_documents.filter((doc) => doc?.status === "active").length;
    if (importedCounts.knowledge_documents?.proposed !== knowledgeProposed || importedCounts.knowledge_documents?.active !== knowledgeActive) {
      errors.push({ code: "count_mismatch", path: "/counts/import/knowledge_documents", message: "Knowledge status counts do not match payload." });
    }
    const variantCount = payload.design_studies.reduce((sum, study) => sum + (Array.isArray(study?.variants) ? study.variants.length : 0), 0);
    const decisionCount = payload.design_studies.reduce((sum, study) => sum + (Array.isArray(study?.decisions) ? study.decisions.length : 0), 0);
    if (importedCounts.design_variants !== undefined && importedCounts.design_variants !== variantCount) {
      errors.push({ code: "count_mismatch", path: "/counts/import/design_variants", message: "Design variant counts do not match payload." });
    }
    if (importedCounts.design_decisions !== undefined && importedCounts.design_decisions !== decisionCount) {
      errors.push({ code: "count_mismatch", path: "/counts/import/design_decisions", message: "Design decision counts do not match payload." });
    }
    if (importedCounts.warnings !== undefined && importedCounts.warnings !== (Array.isArray(plan.warnings) ? plan.warnings.length : 0)) {
      errors.push({ code: "count_mismatch", path: "/counts/import/warnings", message: "Warning counts do not match plan." });
    }
  }

  // Manifest counts and payload artifact metadata consistency.
  const manifestArtifacts = Array.isArray(manifest.artifacts) ? manifest.artifacts : [];
  const manifestBlobs = Array.isArray(manifest.blobs) ? manifest.blobs : [];
  if (manifest.counts?.artifacts !== manifestArtifacts.length) {
    errors.push({ code: "count_mismatch", path: "/artifact-manifest/counts/artifacts", message: "Manifest artifact count does not match entries." });
  }
  if (manifest.counts?.blobs !== manifestBlobs.length) {
    errors.push({ code: "count_mismatch", path: "/artifact-manifest/counts/blobs", message: "Manifest blob count does not match entries." });
  }
  const blobBytesSum = manifestBlobs.reduce((sum, blob) => sum + (Number.isInteger(blob?.size_bytes) ? blob.size_bytes : 0), 0);
  if (manifest.counts?.total_bytes !== blobBytesSum) {
    errors.push({ code: "count_mismatch", path: "/artifact-manifest/counts/total_bytes", message: "Manifest total bytes does not match blobs." });
  }
  const payloadArtifacts = [...payload.artifacts].sort((a, b) => compareStrings(a.id, b.id));
  const manifestArtifactsSorted = [...manifestArtifacts].sort((a, b) => compareStrings(a.id, b.id));
  if (payloadArtifacts.length !== manifestArtifactsSorted.length) {
    errors.push({ code: "artifact_manifest_mismatch", path: "/artifact-manifest/artifacts", message: "Manifest artifacts do not match payload artifacts." });
  } else {
    for (let index = 0; index < payloadArtifacts.length; index += 1) {
      const a = payloadArtifacts[index];
      const b = manifestArtifactsSorted[index];
      if (a.id !== b.id || a.sha256 !== b.sha256 || a.size_bytes !== b.size_bytes || a.storage_key !== b.storage_key || a.mime !== b.mime || a.project_id !== b.project_id) {
        errors.push({ code: "artifact_manifest_mismatch", path: `/artifact-manifest/artifacts/${index}`, message: "Manifest artifact entry does not match payload artifact." });
        break;
      }
    }
  }

  // Blob files on disk.
  const blobByKey = new Map();
  for (const blob of manifestBlobs) {
    const storageKey = blob?.storage_key;
    const blobPath = blob?.path;
    if (typeof storageKey !== "string" || !/^sha256\/[0-9a-f]{2}\/[0-9a-f]{2}\/[0-9a-f]{64}$/.test(storageKey)) {
      errors.push({ code: "invalid_artifact_key", path: "/artifact-manifest/blobs", message: "Blob storage key is invalid." });
      continue;
    }
    if (!verifySafeArtifactPath(blobPath) || blobPath !== `artifacts/${storageKey}`) {
      errors.push({ code: "invalid_artifact_path", path: `/artifact-manifest/blobs/${storageKey}`, message: "Blob path must match the content-addressed storage key." });
      continue;
    }
    const hex = storageKey.split("/")[3];
    if (blob?.sha256 !== `sha256:${hex}`) {
      errors.push({ code: "artifact_hash_mismatch", path: `/artifact-manifest/blobs/${storageKey}`, message: "Blob hash does not match its storage key." });
    }
    blobByKey.set(storageKey, blob);
    let filePath = dir;
    let ok = true;
    for (const segment of blobPath.split("/")) {
      filePath = path.join(filePath, segment);
      let stat;
      try {
        stat = fs.lstatSync(filePath);
      } catch {
        errors.push({ code: "artifact_missing", path: `/${blobPath}`, message: "Manifest blob file is missing." });
        ok = false;
        break;
      }
      if (stat.isSymbolicLink()) {
        errors.push({ code: "artifact_symlink_rejected", path: `/${blobPath}`, message: "Symlinks are not allowed in output artifacts." });
        ok = false;
        break;
      }
      if (!stat.isFile() && !stat.isDirectory()) {
        errors.push({ code: "artifact_not_regular_file", path: `/${blobPath}`, message: "Artifact entry must be a regular file." });
        ok = false;
        break;
      }
      if (stat.isDirectory() && segment === storageKey.split("/")[3]) {
        errors.push({ code: "artifact_not_regular_file", path: `/${blobPath}`, message: "Artifact entry must be a regular file." });
        ok = false;
        break;
      }
    }
    if (!ok) continue;
    const bytes = fs.readFileSync(filePath);
    if (bytes.length !== blob.size_bytes) {
      errors.push({ code: "artifact_size_mismatch", path: `/${blobPath}`, message: "Artifact size does not match the manifest." });
    }
    if (sha256Prefixed(bytes) !== blob.sha256) {
      errors.push({ code: "artifact_hash_mismatch", path: `/${blobPath}`, message: "Artifact bytes do not match the manifest sha256." });
    }
  }
  for (const artifact of manifestArtifacts) {
    const blob = blobByKey.get(artifact?.storage_key);
    if (!blob) {
      errors.push({ code: "artifact_manifest_mismatch", path: `/artifact-manifest/artifacts/${artifact?.id ?? "unknown"}`, message: "Artifact references a missing blob." });
    } else if (blob.sha256 !== artifact.sha256 || blob.size_bytes !== artifact.size_bytes) {
      errors.push({ code: "artifact_manifest_mismatch", path: `/artifact-manifest/artifacts/${artifact?.id ?? "unknown"}`, message: "Artifact metadata does not match its blob." });
    }
  }
  const onDiskFiles = walkRegularFiles(dir, errors);
  const expectedPaths = manifestBlobs.map((blob) => blob?.path?.replace(/^artifacts\//, "")).filter(Boolean).sort();
  const onDiskSorted = [...onDiskFiles].sort();
  if (onDiskSorted.length !== expectedPaths.length || onDiskSorted.some((value, index) => value !== expectedPaths[index])) {
    errors.push({ code: "unexpected_artifact_file", path: "/artifacts", message: "Artifact files on disk do not exactly match the manifest." });
  }

  // Basic referential checks for visual payloads.
  const artifactIds = new Set(payloadArtifacts.map((artifact) => artifact.id));
  const captureIds = new Set((payload.captures ?? []).map((capture) => capture?.id));
  const roundIds = new Set((payload.rounds ?? []).map((round) => round?.id));
  for (const capture of payload.captures ?? []) {
    if (capture?.media?.artifact_id && !artifactIds.has(capture.media.artifact_id)) {
      errors.push({ code: "dangling_artifact_reference", path: "/captures", message: "Capture media references an unknown artifact." });
    }
    if (capture?.round_id && !roundIds.has(capture.round_id)) {
      errors.push({ code: "dangling_round_reference", path: "/captures", message: "Capture references an unknown round." });
    }
    for (const annotation of capture?.annotations ?? []) {
      if (!annotation || typeof annotation !== "object" || !annotation.id) {
        errors.push({ code: "invalid_payload_schema", path: "/captures", message: "Capture annotation is malformed." });
      }
    }
  }
  for (const round of payload.rounds ?? []) {
    if (round?.capture_id && !captureIds.has(round.capture_id)) {
      errors.push({ code: "dangling_capture_reference", path: "/rounds", message: "Round references an unknown capture." });
    }
    for (const roundArtifact of round?.artifacts ?? []) {
      if (!artifactIds.has(roundArtifact?.artifact_id)) {
        errors.push({ code: "dangling_artifact_reference", path: "/rounds", message: "Round references an unknown artifact." });
      }
    }
  }

  // Optional deterministic re-conversion from source export.
  if (options.inputPath) {
    const reconverted = convertInput({
      inputPath: options.inputPath,
      artifactRoot: options.artifactRoot,
      userMap: options.userMap,
      activateKnowledge: options.activateKnowledge,
      ownerApprovalLabel: options.ownerApprovalLabel,
    });
    if (!reconverted.ok) {
      for (const error of reconverted.errors ?? []) {
        errors.push({ code: "input_conversion_failed", path: error.path ?? "/", message: `Source conversion failed: ${error.code}` });
      }
    } else {
      if (!payloadBytes.equals(reconverted.payloadBytes)) {
        errors.push({ code: "input_conversion_mismatch", path: `/${OUTPUT_FILES.payload}`, message: "On-disk payload differs from deterministic source conversion." });
      }
      if (!manifestBytes.equals(reconverted.manifestBytes)) {
        errors.push({ code: "input_conversion_mismatch", path: `/${OUTPUT_FILES.manifest}`, message: "On-disk manifest differs from deterministic source conversion." });
      }
      if (!planBytes.equals(reconverted.planBytes)) {
        errors.push({ code: "input_conversion_mismatch", path: `/${OUTPUT_FILES.plan}`, message: "On-disk plan differs from deterministic source conversion." });
      }
    }
  }

  const sortedErrors = sortErrors(errors);
  const ok = sortedErrors.length === 0;
  return {
    ok,
    verified: ok,
    source_system: plan.source_system,
    source_schema: plan.source_schema,
    source_exported_at: plan.source_exported_at,
    counts: plan.counts?.import,
    redactions: plan.redactions,
    warnings: plan.warnings?.length ?? 0,
    hashes: {
      payload_sha256: actualPayloadHash,
      artifact_manifest_sha256: actualManifestHash,
      plan_sha256: sha256Prefixed(planBytes),
    },
    blob_bytes: blobBytesSum,
    errors: sortedErrors,
  };
}

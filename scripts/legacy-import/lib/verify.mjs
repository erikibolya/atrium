// Independent verification of a legacy import output directory: counts, hashes, manifests and
// optional deterministic re-conversion from the source export.

import fs from "node:fs";
import path from "node:path";
import { checkBundle } from "./integrity.mjs";
import { checkedPath, readRegular } from "./files.mjs";
import { storedArtifactIssue } from "./artifacts.mjs";
import { stableJson, previousJson, sha256Prefixed } from "./util.mjs";
import { sortErrors } from "./context.mjs";
import { scanTextForSecrets } from "./redaction.mjs";
import { loadJsonFile, convertInput, OUTPUT_FILES, PAYLOAD_SCHEMA, MANIFEST_SCHEMA, PLAN_SCHEMA } from "./transform.mjs";

// Enumerate only directories derived from validated storage keys; never descend
// into an unexpected entry or expose an untrusted filename in diagnostics.
function checkTree(dir, blobs, errors) {
  const tree = new Map([["", new Set([...Object.values(OUTPUT_FILES), "artifacts"])], ["artifacts", new Set()]]);
  for (const blob of blobs) {
    let parent = "";
    for (const segment of blob.path.split("/")) {
      if (!tree.has(parent)) tree.set(parent, new Set());
      tree.get(parent).add(segment);
      parent = parent ? `${parent}/${segment}` : segment;
    }
  }
  for (const [relative, expected] of tree) {
    const folder = checkedPath(path.join(dir, relative));
    const handle = fs.opendirSync(folder);
    try {
      let entry;
      while ((entry = handle.readSync())) {
        if (entry.isSymbolicLink() || !expected.delete(entry.name)) {
          errors.push({code: entry.isSymbolicLink() ? "artifact_symlink_rejected" : "unexpected_artifact_file",
            path: relative ? "/artifacts" : "/", message: "Unexpected bundle entry."});
          break;
        }
      }
    } finally { handle.closeSync(); }
    if (expected.size) errors.push({code: "artifact_missing", path: "/artifacts", message: "Missing bundle entry."});
  }
}

function failed(errors) {
  return {ok: false, verified: false, errors: sortErrors(errors)};
}

// 9fcf95c3 emitted one shape for the entire export. Disk data selects only
// the generation; all expected values (including warnings) come from source.
function previousHistory(disk, { payload, plan }) {
  if (payload.source_system === "agentatrium" && disk.tasks.length &&
      disk.tasks.every(t => !("legacy_status" in t))) {
    const tasks = payload.tasks.map(({ legacy_status, ...task }) => task);
    return { payload: { ...payload, tasks }, plan };
  }
  // Without a capture we cannot recover meta.submitted_at from a converted
  // task: the current converter stores meta.updated_at there instead.
  if (payload.source_system !== "redline" || !disk.captures.length ||
      disk.captures.some(c => "legacy_times" in c) ||
      payload.tasks.length !== payload.captures.length) return null;

  const annotationOnly = new Set(plan.warnings
    .filter(w => w.code === "submitted_at_from_annotations").map(w => w.legacy_id));
  const warnings = plan.warnings.filter(w => w.code !== "submitted_at_from_annotations" &&
    w.code !== "submitted_at_inferred_from_created_at");
  const submissions = new Map();
  const captures = payload.captures.map(({ legacy_times, ...capture }) => {
    if (!annotationOnly.has(capture.legacy_id) && legacy_times.submitted_at) {
      submissions.set(capture.task_id, legacy_times.submitted_at);
    }
    return capture;
  });
  const tasks = payload.tasks.map(({ legacy_updated_at, ...task }) => {
    if (submissions.has(task.id)) task.legacy_updated_at = submissions.get(task.id);
    return task;
  });
  const created = new Map(captures.map(c => [c.id, c.created_at]));
  const rounds = payload.rounds.map(r => ({
    ...r, created_at: submissions.get(r.task_id) ?? created.get(r.capture_id),
  }));
  const counts = { ...plan.counts, import: { ...plan.counts.import, warnings: warnings.length } };
  return { payload: { ...payload, captures, tasks, rounds }, plan: { ...plan, warnings, counts } };
}

export function verifyDirectory(dir, options = {}) {
  try {
    dir = checkedPath(dir);
    if (!fs.lstatSync(dir).isDirectory()) throw new Error();
  } catch (error) {
    return failed([{code: error.code === "ENOENT" ? "output_missing" : "output_invalid", path: "/", message: "Output must be an existing real directory."}]);
  }
  try {
    return verify(dir, options);
  } catch {
    return failed([{code: "invalid_bundle", path: "/", message: "Malformed or unreadable bundle."}]);
  }
}

function verify(dir, options) {
  const errors = [];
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

  const { bytes: payloadBytes } = payloadFile;
  const { bytes: manifestBytes } = manifestFile;
  const { bytes: planBytes } = planFile;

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

  const issues = checkBundle(payload, manifest, plan);
  if (issues.length) return failed([...errors, ...issues]);
  // Converter output is canonical UTF-8. Reject duplicate keys, escaped aliases
  // and alternate encodings that a second parser could interpret differently.
  // Only free-form event payloads could have index keys in the old encoding.
  const previous = !payloadBytes.equals(Buffer.from(stableJson(payload)));
  if ((previous && !payloadBytes.equals(Buffer.from(previousJson(payload)))) ||
      !planBytes.equals(Buffer.from(stableJson(plan))) ||
      !manifestBytes.equals(Buffer.from(stableJson(manifest)))) {
    errors.push({code: "noncanonical_json", path: "/", message: "Expected canonical converter JSON."});
  }
  const blobBytesSum = manifest.counts.total_bytes;
  // checkManifest requires one MIME per content digest, including shared blobs.
  const types = new Map(manifest.artifacts.map(a => [a.storage_key, a.mime]));
  for (const blob of manifest.blobs) {
    try {
      const bytes = readRegular(path.join(dir, blob.path), blob.size_bytes);
      if (bytes.length !== blob.size_bytes || sha256Prefixed(bytes) !== blob.sha256) {
        errors.push({code: "artifact_hash_mismatch", path: "/artifacts", message: "Artifact bytes differ from the manifest."});
        continue;
      }
      const code = storedArtifactIssue(bytes, types.get(blob.storage_key));
      if (code) errors.push({code, path: "/artifacts", message: "Stored artifact failed content validation."});
    } catch (error) {
      const code = error instanceof RangeError ? "artifact_size_mismatch" : error.code === "ENOENT" ? "artifact_missing" : "artifact_unreadable";
      errors.push({code, path: "/artifacts", message: "Artifact is missing, oversized or unsafe."});
    }
  }
  try {
    checkTree(dir, manifest.blobs, errors);
  } catch {
    errors.push({ code: "artifact_dir_unreadable", path: "/artifacts", message: "Unsafe or unreadable bundle directory." });
  }

  // Optional deterministic re-conversion from source export.
  if (options.inputPath || options.converted) {
    const reconverted = options.converted ?? convertInput({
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
      const history = options.converted ? null : previousHistory(payload, reconverted);
      const expectedPayload = previous || history
        ? Buffer.from(previousJson((history ?? reconverted).payload)) : reconverted.payloadBytes;
      const expectedPlan = previous || history ? Buffer.from(stableJson({
        ...(history ?? reconverted).plan,
        outputs: {...reconverted.outputs, payload_sha256: sha256Prefixed(expectedPayload)},
      })) : reconverted.planBytes;
      if (!payloadBytes.equals(expectedPayload)) {
        errors.push({ code: "input_conversion_mismatch", path: `/${OUTPUT_FILES.payload}`, message: "On-disk payload differs from deterministic source conversion." });
      }
      if (!manifestBytes.equals(reconverted.manifestBytes)) {
        errors.push({ code: "input_conversion_mismatch", path: `/${OUTPUT_FILES.manifest}`, message: "On-disk manifest differs from deterministic source conversion." });
      }
      if (!planBytes.equals(expectedPlan)) {
        errors.push({ code: "input_conversion_mismatch", path: `/${OUTPUT_FILES.plan}`, message: "On-disk plan differs from deterministic source conversion." });
      }
    }
  }

  if (errors.length) return failed(errors);
  // These are known transfer blockers, never a substitute for server preflight.
  const offlineOnly = [];
  if (previous) offlineOnly.push("previous_json_order");
  if (plan.options.knowledge_activation) offlineOnly.push("knowledge_activation");
  if ([planBytes, payloadBytes, manifestBytes].some(bytes => bytes.length > 8 * 1024 * 1024)) offlineOnly.push("transfer_json_limit");
  if (plan.id_map.length > 10_000) offlineOnly.push("transfer_identity_limit");
  return {
    ok: true,
    verified: true,
    verification_scope: "offline",
    offline_only_reasons: offlineOnly,
    media_validation: manifest.artifacts.some(a => /^(image|video)\//.test(a.mime)) ? "signature_only" : "no_media",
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
    errors: [],
  };
}

import { parseArgs } from "node:util";
import fs from "node:fs";
import path from "node:path";
import { readDatabase } from "./postgres.mjs";
import { readSessions } from "./redline.mjs";
import { checkedPath, readRegular } from "../lib/files.mjs";
import { sha256Prefixed } from "../lib/util.mjs";
import { scanTextForSecrets } from "../lib/redaction.mjs";
import { buildOutputs, convertRaw, loadUserMapFile, writeOutputs } from "../lib/transform.mjs";
import { verifyDirectory } from "../lib/verify.mjs";

function checkArtifacts(root, files) {
  let remaining = 64 * 1024 ** 2;
  for (const file of files) {
    if (!["image/png", "text/plain"].includes(file.mime)
        || typeof file.path !== "string" || file.path.length > 512
        || !file.path.split("/").every(s => /^[a-zA-Z0-9][a-zA-Z0-9._-]{0,119}$/.test(s))
        || !Number.isSafeInteger(file.size_bytes) || file.size_bytes <= 0
        || file.size_bytes > Math.min(remaining, (file.mime === "image/png" ? 16 : 1) * 1024 ** 2)) throw new Error();
    const bytes = readRegular(path.join(root, file.path), file.size_bytes);
    if (bytes.length !== file.size_bytes || sha256Prefixed(bytes) !== file.sha256) throw new Error();
    if (file.mime === "image/png" && scanTextForSecrets(bytes.toString("latin1")).length) throw new Error();
    remaining -= bytes.length;
  }
}

function main() {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: { root: { type: "string" }, out: { type: "string" }, "user-map": { type: "string" } },
  });
  const [mode, system] = positionals;
  if (positionals.length !== 2 || !["redline", "agentatrium"].includes(system)
      || !["dry-run", "write", "verify"].includes(mode) || (mode === "dry-run") !== (values.out === undefined)) throw new Error();
  const root = checkedPath(values.root);
  if (!fs.statSync(root).isDirectory()) throw new Error();
  const out = mode === "dry-run" ? null : checkedPath(values.out, mode === "write");
  if (mode === "write" && fs.lstatSync(out, { throwIfNoEntry: false })) throw new Error();
  const map = values["user-map"] === undefined ? null : loadUserMapFile(values["user-map"]);
  if (map && !map.ok) throw new Error();
  const source = system === "agentatrium" ? readDatabase() : readSessions(root);
  checkArtifacts(root, source.artifacts ?? source.sessions.flatMap(s => s.files));
  const result = buildOutputs(convertRaw(source, { artifactRoot: root, userMap: map?.userMap }));
  if (!result.ok || result.warnings.some(w => /unsupported|truncated|annotation_.*skipped|missing_/.test(w.code))) throw new Error();
  let hashes = { plan_sha256: sha256Prefixed(result.planBytes), payload_sha256: result.outputs.payload_sha256,
    artifact_manifest_sha256: result.outputs.artifact_manifest_sha256 };
  if (mode === "write") {
    result.sourceRoots = [root];
    if (system === "agentatrium") result.sourceRoots.push(process.env.LEGACY_PG_SOCKET);
    if (!writeOutputs(out, result).ok) throw new Error();
  }
  if (out) {
    const verified = verifyDirectory(out, {converted: result});
    if (!verified.verified) throw new Error();
    hashes = verified.hashes;
  }
  return { ok: true, mode, system, verified: Boolean(out), counts: result.counts, hashes,
    redactions: result.redactions, warnings: result.warnings.map(w => w.code) };
}

try {
  console.log(JSON.stringify(main()));
} catch {
  // Neither driver errors, parser excerpts nor untrusted filenames belong in logs.
  console.error("Source extraction or verification failed. Check options, supported schema, limits, paths and hashes (SOURCES.md).");
  process.exitCode = 1;
}

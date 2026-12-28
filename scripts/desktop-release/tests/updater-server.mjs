// Loopback-only Tauri IPC fixture. Windows uses a non-executable payload;
// Linux builds a small program that reports its PID after a real exec.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import https from "node:https";
import path from "node:path";
import { artifactName, LINUX_TARGET, PLATFORM_TARGET, REPO_ROOT, validatePublicKeyBase64 } from "../lib.mjs";
import { packageRelease, signChannelManifest } from "../package.mjs";

const cli = path.join(REPO_ROOT, "apps/desktop/node_modules/@tauri-apps/cli/tauri.js");
const target = process.argv[2];
assert.ok(target === PLATFORM_TARGET || target === LINUX_TARGET);
const linux = target === LINUX_TARGET;
const env = { CI: "true" };
for (const name of ["PATH", "SYSTEMROOT", "USERPROFILE", "TEMP", "TMP", "HOME"]) {
  if (process.env[name]) env[name] = process.env[name];
}
const run = (command, args) => {
  const result = spawnSync(command, args, { env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: 20_000 });
  if (result.status !== 0) throw new Error(`Failed to run ${path.basename(command)} in updater fixture`);
  return result.stdout;
};
const root = REPO_ROOT;
const temp = path.join(root, "apps/desktop/src-tauri/target");
fs.mkdirSync(temp, { recursive: true });
const dir = fs.mkdtempSync(path.join(temp, "update-test-"));
process.on("exit", () => fs.rmSync(dir, { recursive: true, force: true }));
// Ignore host openssl.cnf extensions (some add a conflicting CA:TRUE).
const config = path.join(dir, "test.cnf");
fs.writeFileSync(config, "[req]\ndistinguished_name=dn\n[dn]\n");
const tls = run("openssl", [
  "req", "-config", config, "-x509", "-nodes", "-newkey", "rsa:2048", "-subj", "/CN=localhost",
  "-days", "1", "-addext", "subjectAltName=IP:127.0.0.1",
  "-addext", "basicConstraints=critical,CA:FALSE", "-keyout", "-",
]);
const cert = tls.slice(tls.indexOf("-----BEGIN CERTIFICATE-----"));
const server = https.createServer({ cert, key: tls.slice(0, tls.indexOf(cert)) });
await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
const origin = `https://127.0.0.1:${server.address().port}`;
const pair = run(process.execPath, [cli, "signer", "generate", "--ci"])
  .split(/\r?\n/).filter(line => /^[A-Za-z0-9+/=]{100,}$/.test(line));
assert.equal(pair.length, 2);
const pubkey = validatePublicKeyBase64(pair[1]);
const base = `${origin}/atrium/${linux ? "linux-x86_64/" : ""}dev/`;
const endpoint = `${base}latest.json`;
Object.assign(env, {
  TAURI_SIGNING_PRIVATE_KEY: pair[0], TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "",
  ATRIUM_UPDATER_PUBKEY: pubkey, ATRIUM_UPDATER_DEV_ENDPOINT: endpoint,
  ATRIUM_UPDATER_DEV_ARTIFACT_BASE_URL: base,
});
const bundleDir = path.join(dir, "bundle");
const outDir = path.join(dir, "release");
const version = "1000.0.0-dev.1";
const name = artifactName(target, version);
fs.mkdirSync(bundleDir);
const installer = path.join(bundleDir, name);
if (linux) {
  const { TAURI_SIGNING_PRIVATE_KEY, TAURI_SIGNING_PRIVATE_KEY_PASSWORD } = env;
  delete env.TAURI_SIGNING_PRIVATE_KEY;
  delete env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;
  run(process.argv[3], [path.join(import.meta.dirname, "fixtures/linux_update.rs"), "-C", "strip=symbols", "-o", installer]);
  Object.assign(env, { TAURI_SIGNING_PRIVATE_KEY, TAURI_SIGNING_PRIVATE_KEY_PASSWORD });
} else {
  const payload = fs.readFileSync(path.join(import.meta.dirname, "fixtures/p6_07_test_only/artifact.bin"));
  assert.equal(payload.toString(), "atrium-p6-07-test-artifact-v0.2.0\n");
  fs.writeFileSync(installer, payload);
}
run(process.execPath, [cli, "signer", "sign", "--app-version", version, installer]);
const staged = packageRelease({
  root, bundleDir, outDir, channel: "dev", env, version, commit: "a".repeat(40), target,
});
const signed = signChannelManifest(root, staged, env);
assert.equal(signed.files.length, 5);
assert.equal(fs.readFileSync(path.join(outDir, "SHA256SUMS.txt"), "utf8").trim().split(/\r?\n/).length, 4);
const requests = [];
let corrupt = false;
server.on("request", (req, res) => {
  assert.equal(req.headers.authorization, undefined);
  assert.equal(req.headers.cookie, undefined);
  assert.equal(req.method, "GET");
  if (req.url === "/requests") return res.end(JSON.stringify(requests));
  if (req.url === "/redirect") return res.writeHead(302, { location: endpoint }).end();
  if (req.url === "/large") { res.write("123"); return res.end("456"); }
  if (req.url === "/missing") return res.writeHead(404).end();
  if (req.url === "/corrupt-next") { corrupt = true; return res.end("OK"); }
  const file = [name, "latest.json", "latest.json.sig"].find(value => `${origin}${req.url}` === `${base}${value}`);
  assert.ok(file, "unexpected update path");
  requests.push(file);
  const bytes = fs.readFileSync(path.join(outDir, file));
  if (file === name && corrupt) {
    corrupt = false;
    bytes[bytes.length - 1] ^= 1;
  }
  return res.end(bytes);
});
process.stdin.resume();
process.stdin.on("end", () => process.exit(0));
setTimeout(() => process.exit(1), 90_000).unref();
process.stdout.write(`${JSON.stringify({ endpoint, base, pubkey, cert, outDir })}\n`);

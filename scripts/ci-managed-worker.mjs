// Linux, cached Cargo dependencies, executable temporary storage, and a disposable
// loopback Postgres with CREATEDB: TEST_DATABASE_URL=... node scripts/ci-managed-worker.mjs
import { spawnSync } from 'node:child_process';
import { copyFileSync, cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const db = new URL(process.env.TEST_DATABASE_URL);
if (process.platform !== 'linux' || !['127.0.0.1', '[::1]'].includes(db.hostname) || db.search) {
  throw new Error('Requires Linux and disposable loopback TEST_DATABASE_URL');
}
const tmp = mkdtempSync(join(tmpdir(), 'p309-build-'));
const target = resolve(process.env.CARGO_TARGET_DIR || join(root, 'target'));
const old = 'b'.repeat(40);
function cargo(cwd, commit, args, extra = {}) {
  const result = spawnSync('cargo', args, {
    cwd, stdio: ['ignore', 'pipe', 'inherit'], encoding: 'utf8', timeout: 900_000, maxBuffer: 32 << 20,
    env: { ...process.env, CARGO_TARGET_DIR: target, CARGO_PROFILE_DEV_DEBUG: '0',
      ATRIUM_BUILD_COMMIT: commit, ...extra },
  });
  if (result.stdout && !args.includes('--message-format=json-render-diagnostics')) process.stdout.write(result.stdout);
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`cargo ${args[0]} failed: ${result.status}`);
  return result.stdout;
}
try {
  // Give only the replacement package a new semver, in a private source copy.
  // Keep the lockfile pinned, including the package version in that copy.
  for (const name of ['Cargo.toml', 'Cargo.lock']) {
    copyFileSync(join(root, name), join(tmp, name));
  }
  for (const crate of ['core', 'contracts', 'renderer', 'worker', 'server', 'cli']) {
    const name = `crates/atrium-${crate}/src`;
    cpSync(join(root, name), join(tmp, name), { recursive: true });
    const manifest = `crates/atrium-${crate}/Cargo.toml`;
    copyFileSync(join(root, manifest), join(tmp, manifest));
  }
  const replace = (name, pattern, replacement) => {
    const path = join(tmp, name);
    const text = readFileSync(path, 'utf8');
    if (!pattern.test(text)) throw new Error(`Unexpected package metadata: ${name}`);
    writeFileSync(path, text.replace(pattern, replacement));
  };
  replace('crates/atrium-worker/Cargo.toml', /^version\.workspace = true$/m, 'version = "9.0.0"');
  replace('Cargo.lock', /name = "atrium-worker"\nversion = "[^"]+"/,
    'name = "atrium-worker"\nversion = "9.0.0"');
  const build = ['build', '--locked', '--offline', '-p', 'atrium-worker', '--bin', 'atrium-worker'];
  const bin = join(target, 'debug', 'atrium-worker');
  cargo(tmp, 'a'.repeat(40), build);
  const replacement = join(tmp, 'replacement');
  copyFileSync(bin, replacement);
  cargo(root, old, build);
  const fixed = join(tmp, 'fixed');
  copyFileSync(bin, fixed);
  // Resolve this build's test executable via Cargo, never by globbing a shared target.
  const messages = cargo(root, old, ['test', '--locked', '--offline', '-p', 'atrium-worker',
    '--test', 'p3_09_release', '--no-run', '--message-format=json-render-diagnostics']);
  const artifacts = messages.trim().split('\n').map(line => JSON.parse(line));
  const helper = artifacts.find(m => m.reason === 'compiler-artifact' &&
    m.target.name === 'p3_09_release' && m.target.kind.includes('test'))?.executable;
  if (!helper) throw new Error('Missing HTTPS worker test executable');
  const tests = ['managed_registration', 'managed_https_registration'];
  const result = cargo(root, old, ['test', '--locked', '--offline', '-p', 'atrium-server',
    '--test', 'p3_09_managed', '--', '--color', 'never', '--ignored', '--test-threads=1',
    '--exact', ...tests], {
    P309_FIXED: fixed, P309_REPLACEMENT: replacement, P309_NODE: process.execPath, P309_HTTPS: helper,
  });
  for (const test of tests) {
    if (!result.split('\n').includes(`test ${test} ... ok`)) {
      throw new Error(`${test} did not complete`);
    }
  }
} finally {
  rmSync(tmp, { recursive: true, force: true });
}

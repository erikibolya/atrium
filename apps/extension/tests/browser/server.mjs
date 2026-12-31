import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { constants, watch } from "node:fs";
import { mkdtemp, open, realpath, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "../../../..");
const suite = "p5_03_extension";
const name = "browser_capture_uses_real_storage";

function executable() {
  const out = execFileSync("cargo", [
    "test", "--locked", "-p", "atrium-server", "--test", suite, "--no-run", "--message-format=json",
  ], { cwd: root, encoding: "utf8", maxBuffer: 32 * 1024 * 1024, stdio: ["ignore", "pipe", "inherit"] });
  const matched = out.trim().split("\n").map(line => JSON.parse(line))
    .filter(item => item.reason === "compiler-artifact" && item.target.name === suite && item.executable);
  assert.equal(matched.length, 1);
  return matched[0].executable;
}

async function credentials(path, scenario) {
  const file = await open(path, constants.O_RDONLY | constants.O_NOFOLLOW);
  try {
    const stat = await file.stat();
    assert.ok(stat.isFile() && stat.uid === process.getuid() && (stat.mode & 0o777) === 0o600 && stat.size < 1024);
    const data = JSON.parse(await file.readFile("utf8"));
    assert.match(data.serverUrl, /^http:\/\/127\.0\.0\.1:\d+$/);
    assert.ok(/^atr_pat_[\w-]{43}$/.test(data.token));
    if (scenario === "all-attach-receipt") {
      assert.ok(/^atr_pat_[\w-]{43}$/.test(data.testerToken) && data.testerToken !== data.token);
    } else {
      assert.ok(!("testerToken" in data));
    }
    assert.match(data.projectId, /^[0-9a-f-]{36}$/);
    return data;
  } finally {
    await file.close();
  }
}

export async function withServer(scenario, test) {
  assert.ok(process.platform === "linux" && process.env.TEST_DATABASE_URL, "Requires Linux and TEST_DATABASE_URL");
  const binary = executable();
  const dir = await realpath(await mkdtemp(join(tmpdir(), "atrium-browser-")));
  const path = join(dir, "ready.json");
  const watcher = watch(dir);
  const ready = new Promise((ok, fail) => {
    watcher.on("error", fail);
    watcher.on("change", (_, file) => { if (file === "ready.json") ok(); });
  });
  const child = spawn(binary, [name, "--exact", "--nocapture"], {
    cwd: join(root, "crates/atrium-server"),
    env: { ...process.env, ATRIUM_EXTENSION_BROWSER: path, ATRIUM_EXTENSION_SCENARIO: scenario },
    stdio: ["pipe", "inherit", "inherit"],
  });
  const done = new Promise((ok, fail) => {
    child.once("error", fail);
    child.once("exit", code => ok(code));
  });
  const timeout = setTimeout(() => child.kill(), 330_000);
  let success = false;
  try {
    await Promise.race([ready, done.then(() => { throw new Error("Server fixture terminated before handoff"); })]);
    watcher.close();
    await test(await credentials(path, scenario));
    success = true;
  } finally {
    watcher.close();
    child.stdin.end(success ? "finish\n" : "cancel\n");
    try {
      const code = await done;
      if (success) assert.equal(code, 0, "Rust persistence checks failed");
    } finally {
      clearTimeout(timeout);
      await rm(dir, { recursive: true, force: true });
    }
  }
}

// Linux CI (unprivileged, Node 24, cached Cargo dependencies):
// LEGACY_TEST_PG17_BIN=/usr/lib/postgresql/17/bin node scripts/legacy-import/tests/roundtrip/run.mjs
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { prepare } from "./sources.mjs";

const bin = process.env.LEGACY_TEST_PG17_BIN;
assert.ok(bin && path.isAbsolute(bin), "set LEGACY_TEST_PG17_BIN to an absolute PG17 bin directory");
const cwd = path.resolve(import.meta.dirname, "../../../..");
const flags = ["--offline", "--locked"];
const build = execFileSync("cargo", ["build", ...flags, "-p", "atrium-cli", "--message-format=json-render-diagnostics"],
  { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 16 << 20 });
const cli = build.trim().split("\n").map(line => JSON.parse(line))
  .find(item => item.target?.name === "atrium-cli" && item.executable)?.executable;
assert.ok(cli && path.isAbsolute(cli), "missing atrium-cli executable");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "p803-"));
const data = path.join(tmp, "pg");
const env = { HOME: tmp, LC_ALL: "C", ...(bin === "/pg17/bin" && { LD_LIBRARY_PATH: "/pg17/lib" }) };
const pg = (tool, args) => execFileSync(path.join(bin, tool), args, { env, encoding: "utf8", timeout: 30000 });
try {
  assert.match(pg("postgres", ["--version"]), /PostgreSQL\) 17\./);
  pg("initdb", ["-D", data, "-U", "fixture", "-E", "UTF8", "--auth-local=trust", "--auth-host=reject"]);
  fs.appendFileSync(path.join(data, "postgresql.conf"), "listen_addresses = ''\nunix_socket_directories = '.'\n");
  pg("pg_ctl", ["-D", data, "-l", path.join(tmp, "pg.log"), "-w", "start"]);
  try {
    prepare(tmp, bin, data, pg);
    const url = `postgresql://fixture@localhost/postgres?host=${encodeURIComponent(data)}`;
    execFileSync("cargo", ["test", ...flags, "-p", "atrium-server", "--test", "p8_03_roundtrip", "--", "--ignored"], {
      cwd, stdio: "inherit", env: { ...process.env, TEST_DATABASE_URL: url, DATABASE_URL: url,
        P803_ROOT: tmp, P803_CLI: cli },
    });
    assert.ok(fs.existsSync(path.join(tmp, "passed")), "roundtrip test did not run");
  } finally {
    pg("pg_ctl", ["-D", data, "-m", "fast", "-w", "stop"]);
  }
} finally {
  fs.rmSync(tmp, { recursive: true, force: true });
}

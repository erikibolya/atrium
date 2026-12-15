// Cross-platform test runner for extension unit tests (Node 24 type stripping runs the .ts
// tests directly; @atrium/annotations resolves through the local package dependency to dist/).
import { readdirSync } from "node:fs";
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const extensionRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const testsDir = path.join(extensionRoot, "tests");
const files = readdirSync(testsDir)
  .filter((name) => name.endsWith(".test.ts"))
  .sort()
  .map((name) => path.join(testsDir, name));

if (files.length === 0) {
  console.error("No extension test files found in tests/.");
  process.exit(1);
}

const result = spawnSync(process.execPath, ["--test", ...files], {
  stdio: "inherit",
  cwd: extensionRoot,
});
process.exit(result.status ?? 1);

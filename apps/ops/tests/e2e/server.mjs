// From the workspace root after npm run build --prefix apps/ops.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { accessSync } from "node:fs";

assert.ok(process.env.TEST_DATABASE_URL?.trim(), "TEST_DATABASE_URL is required");
accessSync("apps/ops/dist/index.html");
const output = execFileSync("cargo", [
  "test", "--locked", "-p", "atrium-server", "--test", "p7_02_browser",
  "--", "--ignored", "--nocapture",
], { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
process.stdout.write(output);
assert.match(output, /test result: ok\. 1 passed;/);

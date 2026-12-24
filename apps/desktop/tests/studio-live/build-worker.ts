import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

// Build once before Playwright starts its browser timer. A concurrent Cargo build
// may hold the target lock for several minutes, especially on Windows.
export default function buildWorker() {
  const target = "at_s02_worker_server_e2e";
  const output = execFileSync("cargo", [
    "test", "--locked", "-p", "atrium-server", "--test", target,
    "--no-run", "--message-format=json-render-diagnostics",
  ], {
    cwd: fileURLToPath(new URL("../../../../", import.meta.url)),
    stdio: ["ignore", "pipe", "inherit"],
    encoding: "utf8",
    maxBuffer: 32 * 1024 * 1024,
  });
  for (const line of output.trim().split(/\r?\n/)) {
    const item = JSON.parse(line);
    if (item.reason === "compiler-artifact" && item.target.name === target && item.executable) {
      process.env.ATRIUM_STUDIO_TEST_BINARY = item.executable;
      return;
    }
  }
  throw new Error("Cargo did not produce the Studio test binary.");
}

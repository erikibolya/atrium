import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

// Build once before Playwright starts its browser timer. A concurrent Cargo build
// may hold the target lock for several minutes, especially on Windows.
export default function buildWorker() {
  const binaries = new Map([
    ["at_s02_worker_server_e2e", "ATRIUM_STUDIO_TEST_BINARY"],
    ["p5_06_worker_proof", "ATRIUM_PROOF_TEST_BINARY"],
  ]);
  const output = execFileSync("cargo", [
    "test", "--locked", "-p", "atrium-server", ...[...binaries.keys()].flatMap(target => ["--test", target]),
    "--no-run", "--message-format=json-render-diagnostics",
  ], {
    cwd: fileURLToPath(new URL("../../../../", import.meta.url)),
    stdio: ["ignore", "pipe", "inherit"],
    encoding: "utf8",
    maxBuffer: 32 * 1024 * 1024,
  });
  for (const line of output.trim().split(/\r?\n/)) {
    const item = JSON.parse(line);
    if (item.reason === "compiler-artifact" && item.executable) {
      const key = binaries.get(item.target.name);
      if (key) {
        process.env[key] = item.executable;
        binaries.delete(item.target.name);
      }
    }
  }
  if (binaries.size) throw new Error(`Missing Studio test binaries: ${[...binaries.keys()].join(", ")}`);
}

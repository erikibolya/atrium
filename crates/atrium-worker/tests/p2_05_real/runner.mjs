// Build in the trusted checkout. Only the resulting test and its fixture run with OpenCode.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, realpathSync, statSync } from "node:fs";
import { resolve } from "node:path";

function regular(path) {
    const file = realpathSync(path);
    assert.ok(statSync(file).isFile(), "Only regular files may be mounted");
    return file;
}

function build() {
    const output = execFileSync("cargo", [
        "test", "--offline", "--locked", "-p", "atrium-worker", "--test", "p2_05_real",
        "--no-run", "--message-format=json-render-diagnostics",
    ], {
        stdio: ["ignore", "pipe", "inherit"], encoding: "utf8", maxBuffer: 32 << 20,
        timeout: 900000,
    });
    const worker = resolve(import.meta.dirname, "../..");
    const artifacts = output.trim().split("\n").map(JSON.parse).filter(message =>
        message.reason === "compiler-artifact" && message.executable &&
        message.target.name === "p2_05_real" && message.target.kind.includes("test") &&
        message.manifest_path === resolve(worker, "Cargo.toml") &&
        message.target.src_path === resolve(worker, "tests/p2_05_real.rs"));
    assert.equal(artifacts.length, 1, "Expected exactly one worker smoke test executable");
    return regular(artifacts[0].executable);
}

function launch() {
    assert.equal(process.platform, "linux");
    assert.equal(process.arch, "x64");
    assert.ok(process.argv.length <= 3, "Usage: node runner.mjs [path-to-opencode]");
    const binary = regular(process.argv[2] ?? "/oc251/opencode");
    const digest = "68a16c6e3c1ee6d1872bfdc8d5f42aeedfed863cfff3fc4a69e895678d9e025b";
    assert.equal(createHash("sha256").update(readFileSync(binary)).digest("hex"), digest,
        "Expected the pinned Linux x64 OpenCode 2.5.1 executable");
    const test = build();
    const fixture = regular(resolve(import.meta.dirname, "fixture.mjs"));
    const lib64 = existsSync("/usr/lib64/ld-linux-x86-64.so.2") ? "usr/lib64" : "usr/lib";
    execFileSync("bwrap", [
        "--unshare-all", "--die-with-parent", "--new-session", "--clearenv",
        "--ro-bind", "/usr", "/usr", "--symlink", "usr/bin", "/bin",
        "--symlink", "usr/lib", "/lib", "--symlink", lib64, "/lib64",
        "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--tmpfs", "/home",
        "--setenv", "HOME", "/home", "--setenv", "PATH", "/usr/bin",
        "--ro-bind", regular(process.execPath), "/smoke/node",
        "--ro-bind", fixture, "/smoke/fixture.mjs",
        "--ro-bind", test, "/smoke/test",
        "--ro-bind", binary, "/oc251/opencode",
        "--chdir", "/smoke", "/smoke/node", "/smoke/fixture.mjs", digest,
    ], {stdio: ["ignore", "inherit", "inherit"], timeout: 120000, killSignal: "SIGKILL"});
}

launch();

// Linux x64, Node 24. Optional argument: an offline copy of the exact npm tarball.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream, mkdtempSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pipeline } from "node:stream/promises";

const url = "https://registry.npmjs.org/@opencode/cli-linux-x64/-/cli-linux-x64-2.5.1.tgz";
const sha512 = "U0NG5ofVscMnoZoDas9NUfZ+6dDc26Tm1yhBBpcR2LioteLzy4dyKjxYVFTFjS0UinqiKLn0iJfbDzG4XUONjg==";
const maxBytes = 128 * 1024 * 1024;
const root = resolve(import.meta.dirname, "../..");

async function download(signal) {
    const response = await fetch(url, { redirect: "error", signal });
    if (response.status !== 200 || Number(response.headers.get("content-length")) > maxBytes) {
        await response.body?.cancel();
        throw new Error(`Unexpected registry response (HTTP ${response.status}) or oversized archive`);
    }
    return response.body;
}

export async function* bounded(chunks) {
    let bytes = 0;
    for await (const chunk of chunks) {
        bytes += chunk.byteLength;
        if (bytes > maxBytes) throw new Error("OpenCode archive exceeds byte limit");
        yield chunk;
    }
}

async function stage(local, archive) {
    const signal = AbortSignal.timeout(120_000);
    if (local !== undefined) assert.ok(statSync(local).isFile(), "Expected a regular archive file");
    const source = local === undefined ? await download(signal) : createReadStream(local);
    const hash = createHash("sha512");
    // Hash the private copy as it is written. Never reopen the caller's path for extraction.
    await pipeline(source, bounded, async function* (chunks) {
        for await (const chunk of chunks) {
            hash.update(chunk);
            yield chunk;
        }
    }, createWriteStream(archive, { flags: "wx", mode: 0o600 }), { signal });
    assert.equal(hash.digest("base64"), sha512, "OpenCode 2.5.1 archive SHA-512 mismatch");
}

export async function smoke(local) {
    assert.equal(process.platform, "linux");
    assert.equal(process.arch, "x64");
    const dir = mkdtempSync(join(tmpdir(), "atrium-opencode-"));
    try {
        const archive = join(dir, "cli.tgz");
        await stage(local, archive);
        execFileSync("/usr/bin/tar", ["-xzf", archive, "--no-same-owner", "package/bin/opencode"], {
            cwd: dir, env: { PATH: "/usr/bin" }, timeout: 60_000, stdio: "inherit",
        });
        // The runner pins SHA-256 before building and checks it again inside bubblewrap.
        execFileSync(process.execPath, [
            "crates/atrium-worker/tests/p2_05_real/runner.mjs", join(dir, "package/bin/opencode"),
        ], { cwd: root, stdio: "inherit" });
    } finally {
        rmSync(dir, { recursive: true, force: true });
    }
}

if (import.meta.main) {
    assert.ok(process.argv.length <= 3, "Usage: node scripts/ci/opencode-smoke.mjs [archive.tgz]");
    await smoke(process.argv[2]);
}

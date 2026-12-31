import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { bounded, smoke } from "./opencode-smoke.mjs";

test("registry request pins HTTPS, forbids redirects and sets a deadline", async t => {
    const request = t.mock.method(globalThis, "fetch", async (url, options) => {
        assert.equal(url, "https://registry.npmjs.org/@opencode/cli-linux-x64/-/cli-linux-x64-2.5.1.tgz");
        assert.equal(options.redirect, "error");
        assert.ok(options.signal instanceof AbortSignal);
        return new Response(null, { status: 302, headers: { location: "https://example.invalid/" } });
    });
    await assert.rejects(smoke(), /HTTP 302/);
    assert.equal(request.mock.callCount(), 1);
});

test("oversized declared body and untrusted registry bytes are rejected", async t => {
    const request = t.mock.method(globalThis, "fetch", async () => new Response("wrong"));
    request.mock.mockImplementationOnce(async () =>
        new Response("x", { headers: { "content-length": String(128 * 1024 * 1024 + 1) } }));
    await assert.rejects(smoke(), /oversized archive/);
    await assert.rejects(smoke(), /SHA-512 mismatch/);
});

test("actual byte limit applies across chunks even without Content-Length", async () => {
    const block = Buffer.alloc(1024 * 1024);
    const stream = bounded([...Array(128).fill(block), Buffer.of(1)]);
    for (let i = 0; i < 128; i++) assert.equal((await stream.next()).value, block);
    await assert.rejects(stream.next(), /byte limit/);
});

test("offline CLI rejects corrupt archives before tar and removes staging files", t => {
    const dir = mkdtempSync(join(tmpdir(), "atrium-offline-test-"));
    t.after(() => rmSync(dir, { recursive: true, force: true }));
    const local = join(dir, "wrong.tgz");
    writeFileSync(local, "invalid gzip");
    const result = spawnSync(process.execPath, [join(import.meta.dirname, "opencode-smoke.mjs"), local], {
        env: { TMPDIR: dir }, encoding: "utf8", timeout: 10_000,
    });
    assert.equal(result.status, 1, result.stderr);
    assert.match(result.stderr, /SHA-512 mismatch/);
    assert.deepEqual(readdirSync(dir), ["wrong.tgz"]);
});

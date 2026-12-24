// Exercise the real packaged worker and its OpenCode version probe in the
// offline image test. Nothing is dispatched and the endpoint never grants a lease.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { resolve } from "node:path";

const root = await mkdtemp("/tmp/registration-");
const tokenFile = resolve(root, "fixture.token");
await writeFile(tokenFile, "atr_agt_offline_registration_fixture", { mode: 0o600 });
const endpoint = createServer();
endpoint.listen(0, "127.0.0.1");
await once(endpoint, "listening");
const incoming = once(endpoint, "request", { signal: AbortSignal.timeout(20000) });
const worker = spawn("/opt/atrium/bin/atrium-worker", [], {
    env: {
        PATH: "/usr/bin:/bin",
        ATRIUM_SERVER_URL: `http://127.0.0.1:${endpoint.address().port}`,
        ATRIUM_WORKER_DATA_DIR: resolve(root, "data"),
        ATRIUM_WORKER_TOKEN_FILE: tokenFile,
        ATRIUM_WORKER_OPENCODE_BIN: resolve("package/bin/opencode"),
        ATRIUM_WORKER_OPENCODE_MODELS: "deepseek/deepseek-flash,openai/gpt-6.3-astra#high",
        ATRIUM_WORKER_NAME: "offline-image-test",
    },
    stdio: "ignore",
    timeout: 25000,
});
const exited = once(worker, "exit");
try {
    const [request, response] = await Promise.race([
        incoming,
        exited.then(([code]) => {
            throw new Error(`worker exited before registration, code ${code}`);
        }),
    ]);
    assert.equal(request.method, "POST");
    assert.equal(request.url, "/api/v1/worker/register");
    let body = "";
    for await (const chunk of request) {
        body += chunk;
        assert.ok(body.length < 65536);
    }
    response.writeHead(401).end();
    const { capabilities: caps, protocol_version } = JSON.parse(body);
    assert.equal(protocol_version, 1);
    assert.match(caps.opencode.version, /^v?2\.5\.1$/);
    assert.deepEqual(caps.opencode.models.toSorted(), ["deepseek/deepseek-flash", "openai/gpt-6.3-astra#high"]);
    assert.ok(caps.labels.includes("verify-existing-v1"), "prepared commit verification");
    for (const kind of ["design.generate", "design.render"]) {
        assert.ok(caps.command_kinds.includes(kind), kind);
    }
    const html = caps.renderers.find((item) => item.name === "static-html");
    assert.ok(html?.protocol_versions.includes(1), "static-html protocol 1");
    console.log("Registration PASS: OpenCode", caps.opencode.version,
        "static-html", html.adapter_version, "sandbox modes", caps.sandboxes,
        "verify-existing-v1", caps.opencode.models);
} finally {
    worker.kill();
    endpoint.closeAllConnections();
    endpoint.close();
    await exited;
}

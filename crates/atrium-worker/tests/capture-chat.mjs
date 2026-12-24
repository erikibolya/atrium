// Offline end-to-end check of the actual worker + OpenCode v2 capture session.
// Both the Atrium endpoint and the provider are synthetic loopback services.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdir, mkdtemp, readdir, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { dirname, join, resolve } from "node:path";

const [workerPath, runtimePath] = process.argv.slice(2);
const cancel = process.argv.includes("--cancel");
assert.ok(workerPath && runtimePath, "provide worker and OpenCode 2.5.1 executable paths");
const root = await mkdtemp(resolve("target/capture-test-"));
const config = join(root, "fixture");
const scratch = join(root, "scratch");
await Promise.all([mkdir(config), mkdir(scratch)]);
const token = join(root, "fixture.token");
await writeFile(token, `atr_agt_${crypto.randomUUID()}`, { mode: 0o600 });
const png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
const worker_id = "01900000-0000-7000-8000-000000000001";
const job = {
    command_id: "01900000-0000-7000-8000-000000000002",
    lease_id: "01900000-0000-7000-8000-000000000003",
    lease_token: crypto.randomUUID(),
    lease_ttl_ms: 60_000,
    image: png,
    context: { history: [{ question: "Testovací otázka" }] },
    draft: false,
};
const reply = { answer: "Testovací odpověď" };
let version;
let claimed = false;
let heartbeatSeen = false;
const calls = [];
const result = Promise.withResolvers();
const server = createServer(async (req, res) => {
    try {
        let body = "";
        for await (const chunk of req) body += chunk;
        const send = (data) => res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(data));
        const common = {
            protocol_version: 1, server_time: new Date().toISOString(), desired_state: "run",
            heartbeat_interval_ms: 1000, claim_wait_max_ms: 0, lease_ttl_ms: job.lease_ttl_ms,
            stale_build: false,
        };
        switch (req.url) {
            case "/api/v1/worker/register":
                version = JSON.parse(body).capabilities.opencode.version;
                assert.match(version, /^v?2\.5\.1$/);
                return send({ ...common, worker_id });
            case "/api/v1/worker/heartbeat": {
                const heartbeat = JSON.parse(body);
                const turnActive = heartbeat.active_leases.some(
                    lease => lease.command_id === job.command_id && lease.lease_id === job.lease_id,
                );
                if (turnActive) {
                    heartbeatSeen = true;
                    assert.equal(heartbeat.status, "busy");
                    assert.equal(heartbeat.load.used_slots, 1);
                }
                return send({ ...common, cancel_requested: cancel && turnActive && calls.length ? [job.command_id] : [], revoked: false });
            }
            case "/api/v1/worker/capture-chat/claim":
                if (claimed) return send(null);
                claimed = true;
                return send(job);
            case "/api/v1/worker/capture-chat/result":
                send(true);
                result.resolve(JSON.parse(body));
                return;
            case "/v1/chat/completions": {
                const request = JSON.parse(body);
                calls.push(request);
                res.writeHead(200, { "content-type": "text/event-stream" });
                if (cancel) {
                    res.flushHeaders();
                    return;
                }
                for (const [delta, finish_reason] of [
                    [{ role: "assistant", content: JSON.stringify(reply) }, null], [{}, "stop"],
                ]) {
                    res.write(`data: ${JSON.stringify({
                        id: "local", object: "chat.completion.chunk", created: 1, model: request.model,
                        choices: [{ index: 0, delta, finish_reason }],
                        ...(finish_reason && { usage: { prompt_tokens: 26, completion_tokens: 12, total_tokens: 38 } }),
                    })}\n\n`);
                }
                return res.end("data: [DONE]\n\n");
            }
            default:
                return res.writeHead(204).end();
        }
    } catch (error) {
        res.writeHead(500).end();
        result.reject(error);
    }
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const serverUrl = `http://127.0.0.1:${server.address().port}`;
const model = "capture-fixture/vision";
await writeFile(join(config, "opencode.json"), JSON.stringify({
    model,
    providers: {
        "capture-fixture": {
            package: "@opencode/ai/providers/openai-compatible",
            settings: { baseURL: `${serverUrl}/v1`, apiKey: "local-dummy" },
            models: { vision: { name: "Synthetic vision", capabilities: { input: ["text", "image"], output: ["text"] } } },
        },
    },
}));
const isolation = {
    OPENCODE_DISABLE_MODELS_FETCH: "true",
    OPENCODE_DISABLE_DEFAULT_PLUGINS: "true",
    HTTP_PROXY: "http://127.0.0.1:1", HTTPS_PROXY: "http://127.0.0.1:1", NO_PROXY: "127.0.0.1,localhost",
};
const worker = spawn(resolve(workerPath), [], {
    cwd: root,
    env: {
        ...isolation,
        HOME: root, USERPROFILE: root, TEMP: root, TMP: root,
        PATH: process.env.PATH, SystemRoot: process.env.SystemRoot,
        ATRIUM_SERVER_URL: serverUrl,
        ATRIUM_WORKER_DATA_DIR: join(root, "data"),
        ATRIUM_WORKER_TMP_ROOT: scratch,
        ATRIUM_WORKER_TOKEN_FILE: token,
        ATRIUM_WORKER_TOOLCHAIN_PATH: dirname(resolve(runtimePath)),
        ATRIUM_WORKER_OPENCODE_BIN: resolve(runtimePath),
        ATRIUM_WORKER_OPENCODE_CONFIG_DIR: config,
        ATRIUM_WORKER_OPENCODE_SECRET_ENV: Object.keys(isolation).join(","),
        ATRIUM_WORKER_RUNTIME: "opencode",
        ATRIUM_CAPTURE_CHAT_MODEL: cancel ? `${model}#default` : model,
    },
    stdio: "ignore",
    timeout: 75000,
});
const exited = once(worker, "exit");
try {
    const outcome = await Promise.race([
        result.promise, exited.then(([code]) => {
            throw new Error(`worker exited: ${code}; registered=${Boolean(version)} claimed=${claimed} provider requests=${calls.length}`);
        }),
    ]);
    assert.equal(outcome.command_id, job.command_id);
    assert.equal(outcome.worker_id, worker_id);
    assert.ok(outcome.lease_token === job.lease_token);
    assert.equal(calls.length, 1, "one request to the local vision provider");
    const [request] = calls;
    assert.equal(request.model, "vision");
    assert.ok(JSON.stringify(request.messages).includes("Testovací otázka"));
    const files = request.messages.flatMap(m => Array.isArray(m.content) ? m.content : [])
        .filter(p => p.type === "image_url");
    assert.equal(files.length, 1);
    assert.ok(files[0].image_url.url === png, "the submitted PNG bytes reach the provider");
    assert.equal(request.tools?.length ?? 0, 0, "no executable tools offered");
    if (cancel) {
        assert.ok(heartbeatSeen, "the running turn must be visible to operator cancellation");
        assert.ok(!outcome.reply, "cancelled turns must not return an answer");
        assert.ok(outcome.usage, "cancellation must collect usage");
    } else {
        assert.equal(outcome.reply?.answer, reply.answer);
        assert.equal(outcome.usage?.tokens_in, 26);
        assert.equal(outcome.usage?.tokens_out, 12);
    }
    assert.ok(!(await readdir(scratch)).some(name => name.startsWith("capture-")));
    console.log("Capture PASS:", version, "one image, no tools, temporary directory removed;",
        cancel ? "heartbeat cancellation and billing" : "one answer, usage 26/12");
} finally {
    worker.kill();
    server.closeAllConnections();
    server.close();
    await exited;
    await rm(root, { recursive: true, force: true, maxRetries: 3 });
}

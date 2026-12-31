import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { once } from "node:events";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

const cli = "/oc251/opencode";
assert.equal(import.meta.filename, "/smoke/fixture.mjs", "Use runner.mjs");
assert.deepEqual(readFileSync("/proc/net/dev", "utf8").trim().split("\n").slice(2)
    .map(line => line.split(":")[0].trim()), ["lo"]);
assert.equal(process.cwd(), "/smoke");
assert.equal(createHash("sha256").update(readFileSync(cli)).digest("hex"), process.argv[2]);
const root = mkdtempSync("/tmp/p205-");
const cwd = join(root, "repo");
const password = randomUUID();
const env = {
    PATH: "/usr/bin", HOME: root, TMPDIR: root,
    XDG_CONFIG_HOME: join(root, "config"), XDG_DATA_HOME: join(root, "data"),
    XDG_STATE_HOME: join(root, "state"), XDG_CACHE_HOME: join(root, "cache"),
    OPENCODE_CONFIG_DIR: join(root, "config/opencode"),
    OPENCODE_DB: join(root, "private.db"), OPENCODE_SERVER_PASSWORD: password,
    OPENCODE_DISABLE_AUTOUPDATE: "1", OPENCODE_DISABLE_PROJECT_CONFIG: "1",
    OPENCODE_DISABLE_MODELS_FETCH: "1", OPENCODE_DISABLE_DEFAULT_PLUGINS: "1",
};

let calls = 0;
const closed = Promise.withResolvers();
const provider = createServer(async (req, res) => {
    try {
        assert.equal(req.method, "POST");
        assert.equal(req.url, "/v1/chat/completions");
        let body = "";
        for await (const chunk of req) body += chunk;
        const request = JSON.parse(body);
        assert.equal(request.model, "deepseek-flash");
        assert.equal(request.stream, true);
        const hold = ++calls === 2;
        assert.ok(calls <= 2 && body.includes(hold ? "fixture-interrupt" : "fixture-complete"));
        res.writeHead(200, { "Content-Type": "text/event-stream" });
        const send = (delta, finish_reason, usage) => {
            const chunk = {
                id: "local", object: "chat.completion.chunk", created: 1, model: request.model,
                choices: [{ index: 0, delta, finish_reason }], usage,
            };
            res.write(`data: ${JSON.stringify(chunk)}\n\n`);
        };
        send({role: "assistant"}, null);
        // Give the adapter time to subscribe after POST /prompt.
        await delay(350);
        if (hold) res.once("close", closed.resolve);
        send({content: hold ? "fixture-hold" : "fixture-ok"}, null);
        if (hold) return;
        send({}, "stop", {prompt_tokens: 37, completion_tokens: 5, total_tokens: 42});
        res.end("data: [DONE]\n\n");
    } catch {
        console.error("Unexpected synthetic provider request");
        process.exitCode = 1;
        res.writeHead(400).end();
    }
});

async function listen(server) {
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return server.address().port;
}

async function observe(response) {
    assert.equal(response.status, 200);
    let buffer = "";
    for await (const chunk of response.body.pipeThrough(new TextDecoderStream())) {
        buffer += chunk;
        const lines = buffer.split("\n");
        buffer = lines.pop();
        for (const line of lines) {
            if (!line.startsWith("data:")) continue;
            const event = JSON.parse(line.slice(5));
            const payload = event.payload ?? event;
            if (payload.type === "session.execution.interrupted") {
                const id = (payload.data ?? payload.properties ?? payload).sessionID;
                assert.equal(typeof id, "string", "interrupt missing session ID");
                return id;
            }
        }
    }
    throw Error("SSE ended before interrupt");
}

let server;
const controller = new AbortController();
try {
    mkdirSync(cwd);
    mkdirSync(env.OPENCODE_CONFIG_DIR, {recursive: true});
    assert.equal(execFileSync(cli, ["--version"], {cwd, env, timeout: 10000}).toString().trim(),
        "opencode v2.5.1");
    const providerPort = await listen(provider);
    writeFileSync(join(env.OPENCODE_CONFIG_DIR, "opencode.json"), JSON.stringify({
        model: "deepseek/deepseek-flash",
        providers: {deepseek: {
            package: "@opencode/ai/providers/openai-compatible",
            settings: {baseURL: `http://127.0.0.1:${providerPort}/v1`, apiKey: "local-dummy"},
            models: {"deepseek-flash": {name: "Local"}},
        }},
    }));
    const reservation = createServer();
    const port = await listen(reservation);
    await new Promise(resolve => reservation.close(resolve));
    server = spawn(cli, ["serve", "--hostname", "127.0.0.1", "--port", String(port)],
        {cwd, env, stdio: "ignore"});
    const api = `http://127.0.0.1:${port}/api`;
    const headers = {authorization: "Basic " + Buffer.from(`opencode:${password}`).toString("base64")};
    for (let i = 0; ; i++) {
        assert.ok(i < 100 && server.exitCode === null, "OpenCode startup failed");
        const info = await fetch(`${api}/info`, {headers, signal: AbortSignal.timeout(1000)})
            .catch(() => null);
        if (info?.ok) break;
        await delay(100);
    }
    const interrupted = observe(await fetch(`${api}/event`, {headers,
        signal: AbortSignal.any([controller.signal, AbortSignal.timeout(90000)])}));
    interrupted.catch(() => {});
    const test = spawn("/smoke/test", ["--ignored", "--exact", "real_session_lifecycle"], {
        stdio: "inherit", timeout: 80000,
        env: {...process.env, P205_PORT: String(port), P205_DIRECTORY: cwd, P205_PASSWORD: password},
    });
    const [code] = await once(test, "exit");
    assert.equal(code, 0);
    const [id] = await Promise.race([
        Promise.all([interrupted, closed.promise]),
        delay(5000, null, {ref: false}).then(() => { throw Error("Missing interrupt or disconnect"); }),
    ]);
    assert.equal(id, readFileSync(join(cwd, "cancelled"), "utf8"));
    assert.equal(calls, 2);
    assert.ok(!process.exitCode);
    console.log("Linux OpenCode 2.5.1: SSE, transcript, usage 37/5, cancellation, interrupt and disconnect verified");
} finally {
    controller.abort();
    if (server?.pid && server.exitCode === null && server.signalCode === null) {
        const exit = once(server, "exit");
        server.kill();
        const force = setTimeout(() => server.kill("SIGKILL"), 3000);
        await exit;
        clearTimeout(force);
    }
    provider.closeAllConnections();
    provider.close();
    rmSync(root, {recursive: true, force: true});
}

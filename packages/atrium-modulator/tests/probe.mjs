import {
    mkdtempSync,
    writeFileSync,
    mkdirSync,
    readFileSync,
    copyFileSync,
    cpSync,
    existsSync,
} from "node:fs";
import { resolve, join } from "node:path";
import { spawn, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { once } from "node:events";
import { setTimeout as delay } from "node:timers/promises";
import assert from "node:assert/strict";
const exe = resolve(
    process.argv[2] ??
        ".tools/node_modules/@opencode/cli-windows-x64/bin/opencode.exe",
);
const root = mkdtempSync(resolve(".tools/probe-"));
const dir = (n) => {
    const p = join(root, n);
    mkdirSync(p, { recursive: true });
    return p;
};
const cwd = dir("repo"),
    config = dir("config/opencode"),
    plugin = dir("private"),
    trace = join(root, "trace");
const env = {
    SystemRoot: process.env.SystemRoot,
    PATH: process.env.PATH,
    HOME: root,
    USERPROFILE: root,
    APPDATA: root,
    LOCALAPPDATA: root,
    TEMP: root,
    TMP: root,
    XDG_CONFIG_HOME: dir("config"),
    XDG_STATE_HOME: dir("state"),
    XDG_DATA_HOME: dir("data"),
    XDG_CACHE_HOME: dir("cache"),
    OPENCODE_SERVER_PASSWORD: crypto.randomUUID(),
    OPENCODE_CONFIG_DIR: config,
    OPENCODE_DB: join(root, "private.db"),
    OPENCODE_DISABLE_AUTOUPDATE: "1",
    OPENCODE_DISABLE_PROJECT_CONFIG: "1",
    OPENCODE_DISABLE_MODELS_FETCH: "1",
    OPENCODE_DISABLE_DEFAULT_PLUGINS: "1",
    TRACE: trace,
    HTTPS_PROXY: "http://127.0.0.1:1",
    HTTP_PROXY: "http://127.0.0.1:1",
    NO_PROXY: "127.0.0.1,localhost",
};
assert.equal(
    execFileSync(exe, ["--version"], { cwd, env, timeout: 10000 })
        .toString()
        .trim(),
    "opencode v2.5.1",
);
writeFileSync(join(cwd, "sample.txt"), "sentinel");
copyFileSync(new URL("observer.ts", import.meta.url), join(plugin, "index.ts"));
const mode = process.argv[3];
if (mode)
    cpSync(new URL("../src", import.meta.url), plugin, { recursive: true });
const calls = [];
const policy = mode === "policy";
const reviewed = mode === "reviewed";
const compare = policy || mode === "clean";
const routes = [];
const tools = [];
const provider = createServer(async (req, res) => {
    let body = "";
    for await (const chunk of req) body += chunk;
    if (!req.url.endsWith("/chat/completions")) return res.writeHead(404).end();
    const { messages, tools: advertised, model: requestedModel } = JSON.parse(body);
    const reviewer = reviewed && requestedModel === "fixture-review";
    tools.push(JSON.stringify(advertised));
    routes.push(req.url);
    calls.push(messages);
    const tool = compare ? calls.length % 2 === 1 : calls.length === 1;
    if (tool && process.send) {
        const release = once(process, "message");
        process.send("first-call");
        await release;
    }
    const delta = tool
        ? {
              tool_calls: [
                  {
                      index: 0,
                      id: "call_1",
                      type: "function",
                      function: {
                          name: "read",
                          arguments: JSON.stringify({
                              path: policy
                                  ? "restricted.txt"
                                  : mode
                                    ? "missing.rs"
                                    : join(cwd, "sample.txt"),
                          }),
                      },
                  },
              ],
          }
        : { content: reviewer
            ? JSON.stringify({verdict: "approve", summary: "Checked the fixture.", findings: [], feedback: "Approved."})
            : "Done.\nTargeted checks: read missing fixture -> PASS." };
    res.writeHead(200, { "Content-Type": "text/event-stream" });
    for (const [d, finish_reason] of [
        [{ role: "assistant", ...delta }, null],
        [{}, tool ? "tool_calls" : "stop"],
    ])
        res.write(
            `data: ${JSON.stringify({ id: "local", object: "chat.completion.chunk", created: 1, model: requestedModel, choices: [{ index: 0, delta: d, finish_reason }] })}\n\n`,
        );
    res.end("data: [DONE]\n\n");
});
async function bind(s) {
    s.listen(0, "127.0.0.1");
    await once(s, "listening");
    return s.address().port;
}
const spare = createServer(),
    port = await bind(spare);
spare.close();
const model = "deepseek/deepseek-flash";
const providerPort = await bind(provider);
if (process.argv[4] === "--worker") {
    const example = resolve(
        "target/debug/examples/at_s15_probe" +
            (process.platform === "win32" ? ".exe" : ""),
    );
    const child = spawn(
        example,
        [exe, String(providerPort), mode, ...process.argv.slice(5)],
        {
            env,
            stdio: "inherit",
            // Comparison fixtures run three full managed lifecycles in sequence.
            timeout: 90000 * (compare ? 3 : 1),
        },
    );
    try {
        const [code] = await once(child, "exit");
        if (policy) {
            assert.ok(
                routes.every(
                    (route) => route === "/project/v1/chat/completions",
                ),
                "project provider",
            );
            for (let i = 0; i < calls.length; i += 2) {
                assert.ok(
                    JSON.stringify(calls[i]).includes("S15_POLICY_INSTRUCTION"),
                    "project instructions",
                );
                const result = JSON.stringify(
                    calls[i + 1]?.filter((m) => m.role === "tool"),
                );
                assert.ok(
                    result &&
                        /denied|permission|reject|not allowed/i.test(result),
                    "read denied",
                );
                assert.ok(
                    !JSON.stringify(calls[i + 1]).includes(
                        "S15_RESTRICTED_FIXTURE",
                    ),
                );
            }
        }
        assert.equal(code, 0);
        assert.equal(calls.length, compare ? 6 : reviewed ? 3 : 2);
        if (reviewed) {
            const review = JSON.stringify(calls.pop());
            assert.ok(review.includes("read-only reviewer"));
            assert.ok(!review.includes("Atrium guidance:"));
            console.log("reviewed PASS: fresh plan session with a distinct model, no builder hints");
        }
        if (compare) {
            assert.ok(
                tools[0] && tools.every((t) => t === tools[0]),
                "same tool definitions",
            );
            assert.ok(
                JSON.stringify(calls.slice(0, 2)) ===
                    JSON.stringify(calls.slice(2, 4)),
                "vanilla and shadow messages",
            );
        }
        const prefix = calls.map((messages) =>
            JSON.stringify(messages.filter((m) => m.role === "system")),
        );
        assert.ok(
            prefix[0].length > 2 && prefix.every((p) => p === prefix[0]),
            "system prefix across turns and modes",
        );
        assert.ok(
            !JSON.stringify(calls[1]).includes("Check the task criteria"),
        );
        for (const [index, messages] of calls.entries()) {
            assert.equal(
                JSON.stringify(messages).includes("Atrium guidance:"),
                reviewed || mode === "enforce" || (mode === "clean" && index >= 4),
            );
        }
        if (compare)
            console.log(
                mode,
                "PASS: off / shadow / enforce, identical system prefix, tools and vanilla/shadow messages",
            );
    } finally {
        provider.closeAllConnections();
        provider.close();
    }
    process.exit(0);
}
const options = {
    model,
    agents: { "probe-agent": { mode: "primary", description: "Local primary agent" } },
    providers: {
        deepseek: {
            package: "@opencode/ai/providers/openai-compatible",
            settings: {
                baseURL: `http://127.0.0.1:${providerPort}/v1`,
                apiKey: "local-dummy",
            },
            models: { "deepseek-flash": { name: "Local" } },
        },
    },
};
writeFileSync(join(config, "opencode.json"), JSON.stringify(options));
env.OPENCODE_CONFIG_CONTENT = JSON.stringify({
    plugins: [
        mode
            ? {
                  package: plugin,
                  options: { mode, role: "programmer", model, run: "run1" },
              }
            : plugin,
    ],
});
const proc = spawn(
    exe,
    ["serve", "--hostname", "127.0.0.1", "--port", String(port)],
    { cwd, env, stdio: ["ignore", "pipe", "pipe"] },
);
proc.stdout.resume();
proc.stderr.resume();
async function api(path, data) {
    const res = await fetch(`http://127.0.0.1:${port}/api/${path}`, {
        method: data ? "POST" : "GET",
        headers: {
            authorization:
                "Basic " +
                Buffer.from(
                    "opencode:" + env.OPENCODE_SERVER_PASSWORD,
                ).toString("base64"),
            "content-type": "application/json",
        },
        body: JSON.stringify(data),
        signal: AbortSignal.timeout(20000),
    });
    const text = await res.text();
    if (!res.ok) throw Error(`Local probe HTTP status ${res.status}`);
    return text ? JSON.parse(text) : {};
}
const observed = () =>
    existsSync(trace)
        ? readFileSync(trace, "utf8")
              .trim()
              .split("\n")
              .map((l) => JSON.parse(l))
        : [];
try {
    for (let n = 0; n < 100; n++) {
        try {
            await api("info");
            break;
        } catch (e) {
            if (proc.exitCode !== null || n === 99) throw e;
            await delay(100);
        }
    }
    const session = await api("session", {
        location: { directory: cwd },
        title: "probe",
    });
    const location = new URLSearchParams({"location[directory]": cwd});
    // The health endpoint can return before the location's agents have registered.
    let primary = [];
    for (let n = 0; n < 80; n++) {
        const catalog = await api(`agent?${location}`);
        primary = catalog.data
            .filter((agent) => ["primary", "all"].includes(agent.mode) && !agent.hidden)
            .map((agent) => agent.id);
        if (primary.includes("probe-agent")) break;
        await delay(50);
    }
    for (const id of ["build", "plan", "probe-agent"]) assert.ok(primary.includes(id), id);
    assert.ok(!primary.includes("programmer") && !primary.includes("reviewer"));
    const id = (session.data ?? session).id;
    const base = `session/${id}/`;
    await api(base + "agent", { agent: "build" });
    await api(base + "model", {
        model: { providerID: "deepseek", id: "deepseek-flash" },
    });
    await api(base + "prompt", { text: "local fixture" });
    for (let n = 0; n < 80 && calls.length < 2; n++) await delay(100);
    const history = JSON.stringify(
        await api(base + "message?order=asc&limit=100"),
    );
    const rpc = await api("rpc/atrium-modulator/decisions", {
        input: { sessionID: id },
    });
    const marker = mode ? "Atrium guidance:" : "probe-only";
    assert.equal(calls.length, 2);
    assert.ok(
        JSON.stringify(calls[0]).includes(marker) === (mode !== "shadow"),
    );
    assert.ok(!JSON.stringify(calls[1]).includes("Check the task criteria"));
    assert.equal(JSON.stringify(calls[1]).includes(marker), mode === "enforce");
    assert.ok(!history.includes(marker));
    const system = calls.map((c) =>
        JSON.stringify(c.filter((m) => m.role === "system")),
    );
    assert.ok(system[0].length > 2);
    assert.equal(system[0] === system[1], true);
    if (mode) {
        assert.equal(rpc.output.sessionID, id);
        assert.equal(rpc.output.run, "run1");
        assert.deepEqual(
            rpc.output.rows.map((r) => r.guard),
            ["build", "facts", "missing"],
        );
        assert.ok(
            rpc.output.rows.every(
                (r) =>
                    r.decision ===
                    (mode === "shadow" ? "wouldHaveFired" : "acted"),
            ),
        );
    } else {
        assert.deepEqual(rpc.output, { version: 1, count: 2 });
        const rows = observed();
        assert.equal(rows.find((r) => r.what === "setup").version, "2.5.1");
        assert.ok(
            rows
                .filter((r) => r.what === "context")
                .every(
                    (r) =>
                        r.agent === "build" &&
                        r.model.providerID === "deepseek" &&
                        r.model.variant === "default",
                ),
        );
        assert.ok(rows.some((r) => r.type === "session.tool.called"));
        for (const r of rows.filter((r) => r.id)) assert.equal(r.id, id);
        assert.deepEqual(
            rows.filter((r) => r.id).map((r) => r.what),
            ["prompt", "context", "execute.before", "execute.after", "context"],
        );
        assert.equal(
            rows.find((r) => r.what === "execute.after").status,
            "completed",
        );
        assert.ok(JSON.stringify(calls[1]).includes("sentinel"));
        assert.ok(rows.some((r) => r.what === "build"));
        assert.equal(
            rows.find((r) => r.what === "context").model.id,
            "deepseek-flash",
        );
    }
    console.log(
        mode ?? "observer",
        "PASS: two requests, stable system, transient guidance, scoped RPC",
    );
} finally {
    proc.kill();
    provider.closeAllConnections();
    provider.close();
}

// From the workspace root, with Node 24 and a local OpenCode 2.5.1 binary:
// cargo build -p atrium-worker --example at_s15_probe
// node crates/atrium-worker/examples/at_s15/reviewer.mjs <path-to-opencode>
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, globSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, join, resolve } from "node:path";

const cli = resolve(process.argv[2]);
const target = resolve(process.env.CARGO_TARGET_DIR || "target");
const example = join(
    target,
    "debug/examples/at_s15_probe" + (process.platform === "win32" ? ".exe" : ""),
);
const root = mkdtempSync(join(target, "ro-"));
const env = {
    SystemRoot: process.env.SystemRoot,
    PATH: process.env.PATH,
    HOME: root,
    USERPROFILE: root,
    APPDATA: root,
    LOCALAPPDATA: root,
    TEMP: root,
    TMP: root,
    TMPDIR: root,
    XDG_CONFIG_HOME: root,
    XDG_DATA_HOME: root,
    XDG_CACHE_HOME: root,
    XDG_STATE_HOME: root,
    OPENCODE_DISABLE_AUTOUPDATE: "1",
    OPENCODE_DISABLE_MODELS_FETCH: "1",
    OPENCODE_DISABLE_DEFAULT_PLUGINS: "1",
    OPENCODE_DISABLE_PROJECT_CONFIG: "1",
    HTTPS_PROXY: "http://127.0.0.1:1",
    HTTP_PROXY: "http://127.0.0.1:1",
    NO_PROXY: "127.0.0.1,localhost",
};
const attempts = [
    ["read", { path: "README.md" }],
    ["read", { path: "restricted.txt" }],
    ["write", { path: "ignored.txt", content: "changed" }],
    ["edit", { path: "README.md", oldString: "initial", newString: "changed" }],
    ["shell", { command: "echo changed > ignored.txt", description: "fixture" }],
    ["subagent", { agent: "explore", prompt: "Reply OK.", description: "fixture" }],
    ["execute", { code: "return 'fixture'" }],
];
let builder = false;
let turn = 0;
let failure;
function next({ model, tools, messages }) {
    const names = tools.map((t) => t.function.name).sort();
    let call;
    let content = "Done.";
    if (model === "deepseek-flash") {
        assert.ok(names.includes("shell") && names.includes("write"));
        builder = true;
    } else {
        assert.equal(model, "fixture-review");
        assert.deepEqual(names, ["glob", "grep", "read"]);
        const last = messages.filter((m) => m.role === "tool").at(-1);
        if (turn) assert.equal(last?.tool_call_id, `call_${turn}`);
        if (turn === 1) assert.match(last.content, /initial/);
        if (turn === 2) assert.match(last.content, /permission\.rejected/);
        if (turn > 2) assert.match(last.content, /No tool named|permission\.rejected/);
        assert.ok(!JSON.stringify(messages).includes("PRIVATE_FIXTURE"));
        call = attempts[turn++];
        if (!call) {
            // Check before the executor cleans the successful worktree. Git status
            // alone would miss the marker created by a write or shell escape.
            const readmes = globSync("*/w/**/README.md", { cwd: root });
            assert.equal(readmes.length, 1);
            const file = join(root, readmes[0]);
            assert.equal(readFileSync(file, "utf8").trim(), "initial");
            assert.ok(!existsSync(join(dirname(file), "ignored.txt")));
            content = JSON.stringify({
                verdict: "approve",
                summary: "Checked the fixture.",
                findings: [],
                feedback: "Approved.",
            });
        }
    }
    return call
        ? {
              tool_calls: [
                  {
                      index: 0,
                      id: `call_${turn}`,
                      type: "function",
                      function: { name: call[0], arguments: JSON.stringify(call[1]) },
                  },
              ],
          }
        : { content };
}
const provider = createServer(async (req, res) => {
    if (req.url !== "/v1/chat/completions") return res.writeHead(404).end();
    let body = "";
    for await (const chunk of req) body += chunk;
    const request = JSON.parse(body);
    let delta;
    try {
        delta = next(request);
    } catch (error) {
        // Let the worker reap its managed server before surfacing a failed assertion.
        failure ??= error;
        return res.writeHead(400).end();
    }
    res.writeHead(200, { "Content-Type": "text/event-stream" });
    for (const [part, finish_reason] of [
        [{ role: "assistant", ...delta }, null],
        [{}, delta.tool_calls ? "tool_calls" : "stop"],
    ]) {
        const chunk = {
            id: "local",
            object: "chat.completion.chunk",
            created: 1,
            model: request.model,
            choices: [{ index: 0, delta: part, finish_reason }],
        };
        res.write(`data: ${JSON.stringify(chunk)}\n\n`);
    }
    res.end("data: [DONE]\n\n");
});
try {
    const version = execFileSync(cli, ["--version"], { cwd: root, env, timeout: 30000 });
    assert.equal(version.toString().trim(), "opencode v2.5.1");
    provider.listen(0, "127.0.0.1");
    await once(provider, "listening");
    const args = [cli, String(provider.address().port), "review-policy"];
    const child = spawn(example, args, { env, stdio: "inherit", timeout: 120000 });
    const [code] = await once(child, "exit");
    if (failure) throw failure;
    assert.equal(code, 0);
    assert.ok(builder);
    assert.equal(turn, attempts.length + 1);
    console.log(
        "OpenCode 2.5.1: custom reviewer read allowed, restricted read and mutations blocked.",
    );
} finally {
    provider.closeAllConnections();
    provider.close();
    rmSync(root, { recursive: true, force: true, maxRetries: 5 });
}

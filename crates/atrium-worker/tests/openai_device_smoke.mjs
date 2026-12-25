// Run in a disposable, network-disabled container with OpenCode 2.5.1 and Node 24.
// OpenCode performs the device callback, SQLite writes, refresh locking and
// credential selection. Both the issuer and model transport are local fixtures.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import { copyFile, mkdir, mkdtemp, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { pathToFileURL } from "node:url";

const root = await mkdtemp(join(tmpdir(), "atrium-login-"));
const plugin = join(root, "profile");
const fixture = join(root, "issuer");
await mkdir(plugin);
await mkdir(fixture);
await copyFile(new URL("../src/opencode/client/openai/login.mjs", import.meta.url), join(plugin, "index.ts"));
await copyFile(new URL("./openai/issuer.mjs", import.meta.url), join(fixture, "index.ts"));

async function serve(port, profile, plugins, test, settings = {}) {
  const password = randomUUID();
  const home = join(root, profile);
  await mkdir(home, {recursive:true});
  const process = spawn("/opt/atrium/bin/opencode", ["serve", "--hostname", "127.0.0.1", "--port", String(port)], {
    cwd: home, stdio: "ignore",
    env: { HOME: home, PATH: "/usr/local/bin:/usr/bin:/bin", OPENCODE_SERVER_PASSWORD: password,
      OPENCODE_DB: join(home, "opencode.db"), OPENCODE_DISABLE_AUTOUPDATE: "1", OPENCODE_DISABLE_PROJECT_CONFIG: "true",
      OPENCODE_CONFIG_CONTENT: JSON.stringify({...settings,plugins:plugins.map(p => ({package:pathToFileURL(p + "/").href}))}) },
  });
  const exit = once(process,"exit");
  async function request(path, body) {
    const response = await fetch(`http://127.0.0.1:${port}/api/${path}`, {
      method: body ? "POST" : "GET",
      headers: { authorization: `Basic ${Buffer.from("opencode:"+password).toString("base64")}`,
        "content-type":"application/json" },
      body: body && JSON.stringify(body), signal: AbortSignal.timeout(4000),
    });
    assert.ok(response.ok, path);
    const text = await response.text();
    return text ? JSON.parse(text) : {};
  }
  try {
    for (let tries = 0; ; tries++) {
      try {
        const {data} = await request("integration/openai");
        if (!plugins.length || data.methods.some(m => m.label === "Offline fixture")) break;
      } catch (e) { if (tries > 70) throw e; }
      assert.ok(tries < 80, "fixture did not load");
      await delay(100);
    }
    await test(request);
  } finally {
    process.kill();
    await exit;
  }
}

const access = api => api("rpc/atrium-login/access",{input:{}}).then(r => r.output);
await serve(8122, "failure", [plugin,fixture], async api => {
  for (const [refresh,state] of [["revoked","required"],["retry","offline"]]) {
    await api("credential", {integrationID:"openai",activate:true,value:{
      type:"oauth",methodID:"chatgpt-headless",access:"expired",refresh,expires:1,
    }});
    assert.deepEqual(await access(api), {state});
  }
});
await serve(8123, "login", [plugin,fixture], async api => {
  assert.equal((await access(api)).state, "required");
  await api("credential", {integrationID:"openai",activate:true,value:{
    type:"oauth",methodID:"chatgpt-headless",access:"expired",refresh:"revoked",expires:1,
  }});
  assert.equal((await access(api)).state, "required");
  const path = "integration/openai/connect/oauth";
  const {data} = await api(path,{methodID:"chatgpt-headless"});
  assert.match(data.attemptID,/^[a-zA-Z0-9_-]+$/);
  assert.equal(data.mode, "auto");
  assert.equal(data.instructions,"Enter code: ABCD-1234");
  for (let i=0; ; i++) {
    const result = await api(`${path}/${data.attemptID}`);
    if (result.data.status === "complete") break;
    assert.ok(i<20 && result.data.status === "pending");
    await delay(100);
  }
  const snapshots = await Promise.all(Array.from({length:6},() => access(api)));
  assert.ok(snapshots.every(v => v.access === "renewed" && !("refresh" in v)));
});
await serve(8124, "login", [plugin,fixture], async api => {
  const current = await access(api);
  assert.ok(current.access === "renewed");
  const saved = (await api("credential")).data;
  assert.ok(saved.filter(r => r.active).length === 1 && saved.find(r => r.active).value.refresh === "private");
  await Promise.all(["builder","reviewer"].map((name,index) =>
    serve(8130+index, name, [], async job => {
      assert.equal((await job("credential")).data.length, 0);
      const {data} = await job("credential", {integrationID:"openai",activate:true,value:{
        type:"oauth",methodID:"chatgpt-headless",access:current.access,refresh:"",expires:0,
      }});
      assert.ok(data.active && data.integrationID === "openai" && data.value.refresh === "");
    })
  ));
});

// Verify the actual Authorization header on two turns in one existing session.
// End each turn at the transport boundary; no generation or external request.
const seen = [];
const listener = createServer((request, response) => {
  request.resume();
  if (request.headers["x-fixture-kind"] === "primary") {
    seen.push(["turn-one", "turn-two"].findIndex(key => request.headers.authorization === `Bearer ${key}`));
  }
  response.writeHead(400, { "content-type": "application/json" });
  response.end(JSON.stringify({ error: { type: "invalid_request_error", message: "offline fixture" } }));
});
listener.listen(0, "127.0.0.1");
await once(listener, "listening");
try {
  const route = join(root, "transport");
  await mkdir(route);
  await writeFile(join(route, "index.ts"), `
    export default {
      id: "fixture-transport",
      async setup({ session }) {
        await session.hook("model.request", event => {
          event.baseURL = "http://127.0.0.1:${listener.address().port}/v1";
          event.headers["x-fixture-kind"] = event.kind;
        }, { providerID: "openai" });
      },
    };
  `);
  await serve(8150, "turns", [fixture, route], async job => {
    const install = access => job("credential", { integrationID: "openai", activate: true, value: {
      type: "oauth", methodID: "chatgpt-headless", access, refresh: "", expires: 0,
    } });
    await install("turn-one");
    const model = { providerID: "openai", id: "gpt-6.2-astra" }; // Bundled in 2.5.1.
    for (let tries = 0; ; tries++) {
      const { data } = await job("model");
      if (data.some(m => m.id === model.id && m.providerID === model.providerID && m.enabled &&
        m.settings?.baseURL === "https://chatgpt.com/backend-api/codex")) break;
      assert.ok(tries < 50, "subscription model did not load");
      await delay(100);
    }
    const { data: { id } } = await job("session", { title: "rotation", location: { directory: join(root, "turns") } });
    await job(`session/${id}/model`, { model });
    for (let i = 0; i < 2; i++) {
      if (i) await install("turn-two");
      await job(`session/${id}/prompt`, { text: "synthetic test" });
      for (let tries = 0; ; tries++) {
        if (seen.length > i && (await job(`session/${id}`)).data.outcome === "failed") break;
        assert.ok(tries < 60, "the loopback fixture did not receive a turn");
        await delay(100);
      }
    }
    assert.deepEqual(seen, [0, 1]);
  }, { providers: { openai: { settings: { transport: "http" } } } });
} finally {
  listener.close();
}
console.log("OpenCode: device login, 6 concurrent readers, persisted rotation, isolated profiles and two turns OK");

import test from "node:test";
import assert from "node:assert/strict";
import { locks } from "node:worker_threads";
import {
  CONFIG_STORAGE_KEY,
  ConfigError,
  disconnectConfig,
  loadConfig,
  originPattern,
  type ConnectionConfig,
  type PermissionsLike,
} from "../src/lib/config.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import {
  acceptPairingConfig,
  pairingInstructions,
  pairingOriginPattern,
  pairingScreenModel,
} from "../src/sidepanel/pairing/pairing.ts";
import { renderPairingScreen } from "../src/sidepanel/pairing/pairing-screen.ts";
import { FakeDocument, FakeElement } from "./fake-dom.ts";
import { VALID_PAT, OTHER_PAT } from "./helpers.ts";

function pairingHarness() {
  const storage = createMemoryStorage();
  const grants = new Set<string>();
  const removals: string[] = [];
  const permissions: PermissionsLike = {
    async contains({ origins }) { return origins.every(origin => grants.has(origin)); },
    async request({ origins }) {
      for (const origin of origins) grants.add(origin);
      return true;
    },
    async remove({ origins }) {
      removals.push(...origins);
      for (const origin of origins) grants.delete(origin);
      return true;
    },
  };
  const pair = (serverUrl: string, expected?: ConnectionConfig) =>
    acceptPairingConfig({ serverUrl, token: VALID_PAT, expected }, { permissions, storage });
  return { storage, grants, permissions, removals, pair };
}

test("switch releases only a different origin, after the new config is durable", async () => {
  const h = pairingHarness();
  const first = await h.pair("https://first.test/a");
  const second = await h.pair("https://FIRST.test:443/b", first.config);
  assert.deepEqual(h.removals, []);
  const remove = h.permissions.remove!;
  let savedAtRemoval;
  h.permissions.remove = async query => {
    savedAtRemoval = await loadConfig(h.storage);
    return remove(query);
  };
  const third = await h.pair("https://next.test/a", second.config);
  assert.deepEqual(savedAtRemoval, third.config);
  assert.deepEqual(h.removals, ["https://first.test/*"]);
  assert.deepEqual([...h.grants], ["https://next.test/*"]);
});

test("denial and failed writes retain the previous pairing and release only unused grants", async () => {
  const h = pairingHarness();
  const { config } = await h.pair("https://first.test/a");
  const request = h.permissions.request;
  h.permissions.request = async () => false;
  await assert.rejects(h.pair("https://denied.test", config), { code: "host_permission_required" });
  h.permissions.request = request;
  h.storage.set = async () => { throw new Error("quota"); };
  await assert.rejects(h.pair("https://first.test/b", config), /quota/);
  await assert.rejects(h.pair("https://other.test", config), /quota/);
  assert.deepEqual(await loadConfig(h.storage), config);
  assert.deepEqual(h.removals, ["https://other.test/*"]);
  assert.deepEqual([...h.grants], ["https://first.test/*"]);
});

test("a late gesture cannot overwrite another panel or revoke its shared origin", async () => {
  for (const winner of ["https://late.test/b", "https://winner.test"]) {
    const h = pairingHarness();
    const { config } = await h.pair("https://first.test");
    const request = h.permissions.request;
    let resume!: () => void;
    h.permissions.request = query => new Promise(resolve => {
      resume = () => resolve(request(query));
    });
    const late = h.pair("https://late.test/a", config);
    assert.equal(typeof resume, "function", "request must run synchronously in the gesture");
    h.permissions.request = request;
    const current = await h.pair(winner, config);
    resume();
    await assert.rejects(late, { code: "connection_changed" });
    assert.deepEqual(await loadConfig(h.storage), current.config);
    assert.deepEqual([...h.grants], [originPattern(winner)]);
  }
});

test("re-pair waits for disconnect cleanup and refuses a grant lost while waiting", async () => {
  const descriptor = Object.getOwnPropertyDescriptor(navigator, "locks");
  Object.defineProperty(navigator, "locks", { configurable: true, value: locks });
  try {
    const h = pairingHarness();
    const { config } = await h.pair("https://first.test/a");
    const remove = h.permissions.remove!;
    let release!: () => void;
    const blocked = new Promise<void>(resolve => { release = resolve; });
    let entered!: () => void;
    const started = new Promise<void>(resolve => { entered = resolve; });
    let locked = false;
    h.permissions.remove = async query => {
      locked = (await locks.query()).held.some(lock => lock.name === CONFIG_STORAGE_KEY);
      entered();
      await blocked;
      return remove(query);
    };
    const disconnect = disconnectConfig(h.storage, config, h.permissions);
    await Promise.race([started, disconnect.then(() => assert.fail("cleanup was skipped"))]);
    const cleared = await loadConfig(h.storage);
    const retry = h.pair("https://first.test/b", cleared);
    release();
    await disconnect;
    assert.ok(locked);
    await assert.rejects(retry, { code: "host_permission_required" });
    assert.deepEqual(await loadConfig(h.storage), cleared);
    assert.equal(h.grants.size, 0);
    await h.pair("https://first.test/b", cleared);
    assert.deepEqual([...h.grants], ["https://first.test/*"]);
  } finally {
    if (descriptor) Object.defineProperty(navigator, "locks", descriptor);
    else Reflect.deleteProperty(navigator, "locks");
  }
});

test("acceptPairingConfig requests host permission only for the server origin and stores the token only in local storage", async () => {
  const storage = createMemoryStorage();
  const permissionRequests: Array<{ origins: string[] }> = [];
  const permissions: PermissionsLike = {
    async contains() {
      return false;
    },
    async request(query) {
      permissionRequests.push(query);
      return true;
    },
    async remove() {
      return true;
    },
  };
  const accepted = await acceptPairingConfig(
    { serverUrl: "https://atrium.example.test/", token: ` ${VALID_PAT} ` },
    { storage, permissions },
  );

  assert.deepEqual(permissionRequests, [{ origins: ["https://atrium.example.test/*"] }]);
  assert.equal(accepted.origin, "https://atrium.example.test");
  assert.equal(accepted.granted, true);
  assert.equal(accepted.config.server_url, "https://atrium.example.test");
  assert.equal(accepted.config.token, VALID_PAT);
  assert.equal(accepted.config.connected, false);
  const display = accepted.display;
  assert.equal(JSON.stringify(display).includes(VALID_PAT), false);
  assert.deepEqual(Object.keys(display).sort(), [
    "connected",
    "connected_at",
    "has_token",
    "profile",
    "project_id",
    "projects",
    "server_url",
  ]);

  // Token is stored only under the single local config key (no sync/secondary copy).
  const all = await storage.get(null);
  assert.deepEqual(Object.keys(all), [CONFIG_STORAGE_KEY]);
  assert.equal(JSON.stringify(all).includes(VALID_PAT), true);
  const loaded = await loadConfig(storage);
  assert.equal(loaded.token, VALID_PAT);
  assert.equal(loaded.connected, false);
});

test("acceptPairingConfig refuses without host permission and never saves or echoes the token", async () => {
  const storage = createMemoryStorage();
  await assert.rejects(
    () =>
      acceptPairingConfig(
        { serverUrl: "https://atrium.example.test", token: VALID_PAT },
        {
          storage,
          requestPermission: async () => false,
        },
      ),
    (error: unknown) => {
      assert.ok(error instanceof ConfigError);
      assert.equal(error.code, "host_permission_required");
      assert.match(error.message, /https:\/\/atrium\.example\.test/);
      assert.equal(error.message.includes(VALID_PAT), false);
      return true;
    },
  );
  assert.deepEqual(await storage.get(null), {});

  await assert.rejects(
    () =>
      acceptPairingConfig(
        { serverUrl: "https://atrium.example.test", token: VALID_PAT },
        {
          storage,
          requestPermission: async () => {
            throw new Error("permission API failed");
          },
        },
      ),
    (error: unknown) => {
      assert.ok(error instanceof ConfigError);
      assert.equal(error.code, "permission_failed");
      assert.equal(error.message.includes(VALID_PAT), false);
      return true;
    },
  );
  assert.deepEqual(await storage.get(null), {});
});

test("acceptPairingConfig validates input before requesting permission and reuses a saved token for the same origin only", async () => {
  const storage = createMemoryStorage();
  let called = 0;
  const permissions: PermissionsLike = {
    async contains() {
      return false;
    },
    async request() {
      called += 1;
      return true;
    },
    async remove() {
      return true;
    },
  };
  await assert.rejects(
    () =>
      acceptPairingConfig(
        { serverUrl: "https://atrium.example.test", token: "atr_agt_not-a-pat" },
        { storage, permissions },
      ),
    /Atrium PAT/i,
  );
  assert.equal(called, 0);
  assert.deepEqual(await storage.get(null), {});

  // Saved token reuse for the same server with a blank token field (existing connect UX).
  const first = await acceptPairingConfig(
    { serverUrl: "https://atrium.example.test", token: VALID_PAT },
    { storage, permissions },
  );
  const reused = await acceptPairingConfig(
    {
      serverUrl: "https://atrium.example.test/",
      token: "",
      savedToken: first.config.token,
      savedServerUrl: first.config.server_url,
    },
    { storage, permissions },
  );
  assert.equal(reused.config.token, VALID_PAT);
  // A different server with a blank token must not send the saved token there.
  await assert.rejects(
    () =>
      acceptPairingConfig(
        {
          serverUrl: "https://other.example.test",
          token: "",
          savedToken: first.config.token,
          savedServerUrl: first.config.server_url,
        },
        { storage, permissions },
      ),
    /token/i,
  );
  // New token replaces the old one; only the new token remains in local storage.
  const replaced = await acceptPairingConfig(
    { serverUrl: "https://atrium.example.test", token: OTHER_PAT },
    { storage, permissions },
  );
  assert.equal(replaced.config.token, OTHER_PAT);
  const stored = JSON.stringify(await storage.get(null));
  assert.equal(stored.includes(OTHER_PAT), true);
  assert.equal(stored.includes(VALID_PAT), false);
});

test("pairing instructions and status models are localized EN/CS and expose no token", () => {
  const enSteps = pairingInstructions("en");
  const csSteps = pairingInstructions("cs");
  assert.equal(enSteps.length, 4);
  assert.equal(csSteps.length, 4);
  for (const [index, step] of enSteps.entries()) {
    assert.ok(step.trim().length > 0);
    assert.notEqual(step, csSteps[index]);
  }
  assert.equal(pairingOriginPattern("https://atrium.example.test/path"), "https://atrium.example.test/*");

  const base = {
    schema_version: 1 as const,
    server_url: "https://atrium.example.test",
    token: "",
    connected: false,
    connected_at: null,
    project_id: null,
    profile: null,
    projects: [],
  };
  const offlineEn = pairingScreenModel(base, "en");
  assert.equal(offlineEn.state, "offline");
  assert.equal(offlineEn.tone, "neutral");
  assert.match(offlineEn.text, /Not paired/);
  const offlineCs = pairingScreenModel(base, "cs");
  assert.equal(offlineCs.state, "offline");
  assert.notEqual(offlineCs.text, offlineEn.text);

  const unverified = pairingScreenModel({ ...base, token: VALID_PAT }, "en");
  assert.equal(unverified.state, "unverified");
  assert.equal(unverified.tone, "warn");
  assert.match(unverified.text, /atrium\.example\.test/);
  assert.equal(unverified.text.includes(VALID_PAT), false);

  const connected = pairingScreenModel(
    {
      ...base,
      token: VALID_PAT,
      connected: true,
      connected_at: "2026-12-16T10:00:00.000Z",
      profile: {
        account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
        display_name: "Erik",
        email: "erik@example.test",
        scopes: ["capture:write"],
        read_only: false,
      },
    },
    "cs",
  );
  assert.equal(connected.state, "connected");
  assert.equal(connected.tone, "ok");
  assert.match(connected.text, /atrium\.example\.test/);
});

test("renderPairingScreen renders safe DOM steps and pairing status without token material", () => {
  const doc = new FakeDocument();
  const globalObject = globalThis as { document?: unknown };
  const previous = globalObject.document;
  globalObject.document = doc;
  try {
    const steps = doc.createElement("div") as unknown as HTMLElement;
    const status = doc.createElement("p") as unknown as HTMLElement;
    const config = {
      schema_version: 1 as const,
      server_url: "https://atrium.example.test",
      token: VALID_PAT,
      connected: false,
      connected_at: null,
      project_id: null,
      profile: null,
      projects: [],
    };
    const result = renderPairingScreen({ steps, status }, config, "cs");
    assert.equal(result.model.state, "unverified");
    const fakeSteps = steps as unknown as FakeElement;
    assert.equal(fakeSteps.children.length, 4);
    assert.equal(fakeSteps.children[0]?.textContent.startsWith("1. "), true);
    const statusEl = status as unknown as FakeElement;
    assert.match(statusEl.textContent, /atrium\.example\.test/);
    assert.equal(statusEl.dataset.pairingState, "unverified");
    assert.equal(statusEl.dataset.tone, "warn");
    assert.equal(fakeSteps.textContent.includes(VALID_PAT), false);
    assert.equal(statusEl.textContent.includes(VALID_PAT), false);
    assert.equal(doc.allElements.some((element) => element.tagName === "IMG"), false);
  } finally {
    if (previous === undefined) delete globalObject.document;
    else globalObject.document = previous;
  }
});

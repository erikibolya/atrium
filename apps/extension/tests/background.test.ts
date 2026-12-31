import assert from "node:assert/strict";
import test from "node:test";
import { setImmediate } from "node:timers/promises";
import { RecordingManager } from "../src/background/recording.ts";
import { loadConfig, saveConfig } from "../src/lib/config.ts";
import { describeError } from "../src/lib/i18n.ts";
import { MSG, type MessageResponse } from "../src/lib/messages.ts";
import { DRAFTS_STORAGE_KEY, emptyDraftStore } from "../src/lib/drafts.ts";
import { IndexedDbRecordingMediaStore, RECORDINGS_STORAGE_KEY, emptyRecordingStore } from "../src/lib/recording-drafts.ts";
import { screenshotMedia } from "../src/lib/screenshot-media.ts";
import { serializedStorageWrite } from "../src/lib/storage-writer.ts";
import { ACTIVE_SESSION_KEY } from "../src/lib/router.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { IDS, VALID_PAT, OTHER_PAT } from "./helpers.ts";

const loadWorker = (name: string) => import(`../src/background.ts?${name}`);

test("boot retries committed media cleanup behind outstanding storage writes", async t => {
  const key = "a".repeat(64);
  const local = createMemoryStorage({
    [DRAFTS_STORAGE_KEY]: { ...emptyDraftStore(), retired: [key] },
    [RECORDINGS_STORAGE_KEY]: emptyRecordingStore(),
    "atrium.media.cleanup.v1": [{ id: IDS.draft, revision: IDS.round }],
  });
  const remove = t.mock.method(IndexedDbRecordingMediaStore.prototype, "delete", async () => {});
  const prune = t.mock.method(screenshotMedia, "prune", async () => {});
  Object.assign(globalThis, { chrome: { runtime: {}, storage: { local, session: createMemoryStorage() } } });
  let release!: () => void;
  const blocked = new Promise<void>(resolve => { release = resolve; });
  const writing = serializedStorageWrite(local, () => blocked);
  await loadWorker("retired-media");
  assert.equal(remove.mock.callCount(), 0);
  assert.equal(prune.mock.callCount(), 0);
  release();
  await writing;
  await serializedStorageWrite(local, async () => {});
  assert.deepEqual(remove.mock.calls[0]?.arguments, [IDS.draft, IDS.round]);
  assert.deepEqual(prune.mock.calls[0]?.arguments, [new Set(), new Set([key])]);
  assert.deepEqual((await local.get(DRAFTS_STORAGE_KEY))[DRAFTS_STORAGE_KEY], emptyDraftStore());
});

function event<T extends unknown[]>() {
  const listeners: ((...args: T) => unknown)[] = [];
  return {
    addListener(listener: (...args: T) => unknown) { listeners.push(listener); },
    emit(...args: T) { return listeners.map(listener => listener(...args)); },
  };
}

test("worker registers safely without Chrome or storage", async () => {
  await import("../src/background.ts");
  Object.assign(globalThis, { chrome: { runtime: {} } });
  await loadWorker("missing-storage");
});

test("toolbar action grants activeTab before opening the panel for that window", async () => {
  const onClicked = event<[{ windowId: number }]>();
  const opened: unknown[] = [];
  const behavior: unknown[] = [];
  Object.assign(globalThis, { chrome: {
    runtime: {}, action: { onClicked },
    storage: { local: createMemoryStorage(), session: createMemoryStorage() },
    sidePanel: {
      async setPanelBehavior(value: unknown) { behavior.push(value); },
      async open(value: unknown) { opened.push(value); },
    },
  } });
  await loadWorker("active-tab");
  assert.deepEqual(opened, []);
  onClicked.emit({ windowId: 7 });
  assert.deepEqual(opened, [{ windowId: 7 }]);
  assert.deepEqual(behavior, [{ openPanelOnActionClick: false }]);
});

test("the worker checks host permission at every request and disconnects a revoked grant", async t => {
  const id = "e".repeat(32);
  const origin = `chrome-extension://${id}`;
  const getURL = (path: string) => `${origin}/${path}`;
  const panel = { id, origin, url: getURL("sidepanel.html") };
  const onMessage = event<[unknown, unknown, (response: MessageResponse) => void]>();
  const onRemoved = event<[{ origins?: string[]; permissions?: string[] }]>();
  const storage = { local: createMemoryStorage(), session: createMemoryStorage() };
  const server = "https://atrium.test:8443/work";
  const pattern = "https://atrium.test:8443/*";
  const checks: string[][] = [];
  let granted = true;
  const permissions = {
    onRemoved,
    async contains({ origins }: { origins: string[] }) {
      checks.push(origins);
      return granted;
    },
  };
  await saveConfig({ server_url: server, token: VALID_PAT, connected: false }, storage.local);
  const local = { drafts: ["private draft"], queue: ["original key"] };
  await storage.local.set(local);
  Object.assign(globalThis, { chrome: { storage, permissions, runtime: { id, getURL, onMessage } } });
  const calls: string[] = [];
  t.mock.method(globalThis, "fetch", async (input: string) => {
    calls.push(input);
    // The operator revoked permission after the public health endpoint.
    granted = false;
    return Response.json({ status: "ok" });
  });
  await loadWorker("host-grant");
  await setImmediate();
  onRemoved.emit({ permissions: ["offscreen"] });
  await setImmediate();
  assert.ok((await loadConfig(storage.local)).token === VALID_PAT);
  function verify() {
    return new Promise<MessageResponse>(resolve => {
      onMessage.emit({ type: MSG.apiTestConnection }, panel, resolve);
    });
  }
  const response = await verify();
  assert.deepEqual(calls, [`${server}/health/live`]);
  assert.equal(response.ok, false);
  assert.equal(response.error.code, "host_permission_required");
  assert.match(describeError(response.error, "en"), /reconnect/i);
  assert.match(describeError(response.error, "cs"), /připoj/i);
  assert.ok(checks.length >= 2 && checks.every(list => list.length === 1 && list[0] === pattern));
  onRemoved.emit({ origins: [pattern] });
  await setImmediate();
  const disconnected = await loadConfig(storage.local);
  assert.equal(disconnected.connected, false);
  assert.equal(disconnected.token.length, 0);
  assert.deepEqual(await storage.local.get(Object.keys(local)), local);
  // Delayed notification for the first origin must leave a replacement alone.
  granted = true;
  await saveConfig({ server_url: "https://other.test", token: OTHER_PAT, connected: false }, storage.local);
  onRemoved.emit({ origins: [pattern] });
  await setImmediate();
  assert.ok((await loadConfig(storage.local)).token === OTHER_PAT);
  assert.equal(calls.length, 1);
});

test("worker protects storage, gates dispatch, binds trace identity and releases overlay grants", async t => {
  const id = "b".repeat(32);
  const origin = `chrome-extension://${id}`;
  const getURL = (path: string) => `${origin}/${path}`;
  const panel = { id, origin, url: getURL("sidepanel.html") };
  const page = { id, origin: "https://example.test", url: "https://example.test/", tab: { id: 8 }, frameId: 0 };
  const onMessage = event<[unknown, unknown, (response: unknown) => void]>();
  const onConnect = event<[unknown]>();
  const onRemoved = event<[number]>();
  const onUpdated = event<[number, object, object]>();
  const sent: unknown[][] = [];
  const access: unknown[] = [];
  const area = () => ({
    ...createMemoryStorage(),
    async setAccessLevel(options: unknown) { access.push(options); },
  });
  const storage = { local: area(), session: area() };
  Object.assign(globalThis, { chrome: {
    storage, runtime: { id, getURL, onMessage, onConnect },
    tabs: { onRemoved, onUpdated, async sendMessage(...args: unknown[]) { sent.push(args); } },
  } });
  const closed = t.mock.method(RecordingManager.prototype, "handlePanelClosed");
  const recover = t.mock.method(RecordingManager.prototype, "recover");
  const action = t.mock.method(RecordingManager.prototype, "handleActionMessage");
  await loadWorker("worker");
  assert.equal(recover.mock.callCount(), 1);
  assert.deepEqual(access, [{ accessLevel: "TRUSTED_CONTEXTS" }, { accessLevel: "TRUSTED_CONTEXTS" }]);
  function request(message: unknown, sender: unknown) {
    return new Promise<unknown>(resolve => assert.deepEqual(onMessage.emit(message, sender, resolve), [true]));
  }
  assert.deepEqual(onMessage.emit({ type: MSG.offscreenRecordingStop }, panel, () => assert.fail()), [false]);
  assert.deepEqual(await request({ type: MSG.traceAction, tabId: 9 }, page), { ok: true, accepted: true });
  assert.equal(action.mock.calls[0]?.arguments[1], 8);
  const session = { schema_version: 1, tab_id: 8, draft_id: IDS.draft, grant: IDS.round };
  for (const release of [
    () => onRemoved.emit(8),
    () => onUpdated.emit(8, { status: "loading" }, {}),
    () => onUpdated.emit(8, { url: page.url }, {}),
  ]) {
    await storage.session.set({ [ACTIVE_SESSION_KEY]: session });
    const forbidden = await request({ type: MSG.overlayClose, draftId: IDS.draft }, page);
    assert.match(JSON.stringify(forbidden), /forbidden/);
    onRemoved.emit(9);
    onUpdated.emit(8, { title: "title" }, {});
    await setImmediate();
    assert.equal((await storage.session.get(ACTIVE_SESSION_KEY))[ACTIVE_SESSION_KEY], session);
    release();
    await setImmediate();
    assert.deepEqual(await storage.session.get(ACTIVE_SESSION_KEY), {});
    assert.deepEqual(sent.pop(), [
      8, { type: MSG.hostClose, draftId: IDS.draft, grant: IDS.round }, { frameId: 0 },
    ]);
  }
  function connect(sender: unknown) {
    const onDisconnect = event<[]>();
    onConnect.emit({ name: "atrium-sidepanel", sender, onDisconnect });
    return () => onDisconnect.emit();
  }
  for (const sender of [undefined, page, { ...panel, id: "foreign" }, { ...panel, tab: page.tab },
    { ...panel, url: `${panel.url}#spoof` }, { ...panel, frameId: 2 }]) {
    assert.deepEqual(connect(sender)(), []);
  }
  const first = connect(panel);
  const second = connect(panel);
  first();
  assert.equal(closed.mock.callCount(), 0);
  second();
  second();
  assert.equal(closed.mock.callCount(), 1);
});

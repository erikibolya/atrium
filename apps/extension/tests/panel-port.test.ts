import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test, { type TestContext } from "node:test";
import { setImmediate } from "node:timers/promises";
import { MSG } from "../src/lib/messages.ts";
import {
  RECORDING_STATE_STORAGE_KEY, idleRecordingStatus, loadRecordingSession, loadRecordingStatus, loadRecordingStore,
  persistRecordingSession, persistRecordingStatus,
} from "../src/lib/recording-drafts.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { RECORDING_PROBE } from "../src/offscreen/recorder-core.ts";
import { FakeDocument, FakeEvent, parseHtmlIntoDocument } from "./fake-dom.ts";
import { IDS, validViewport } from "./helpers.ts";

const id = "b".repeat(32);
const origin = `chrome-extension://${id}`;
const getURL = (path: string) => `${origin}/${path}`;
const panel = { id, origin, url: getURL("sidepanel.html"), frameId: 0, documentLifecycle: "active" };
const live = {
  ...idleRecordingStatus(), state: "recording", kind: "video", recording_id: IDS.draft,
  started_at: Date.now(), tab_id: 8,
} as const;

function event<T extends unknown[]>() {
  const listeners: ((...args: T) => void)[] = [];
  return {
    addListener(listener: (...args: T) => void) { listeners.push(listener); },
    emit(...args: T) { for (const listener of listeners) listener(...args); },
  };
}

async function boot(t: TestContext, mode: "live" | "idle" | "throw" | "reject" = "live") {
  const local = createMemoryStorage();
  const session = createMemoryStorage();
  if (mode !== "idle") {
    await persistRecordingSession({
      schema_version: 1, recording_id: IDS.draft, kind: "video", tab_id: 8, window_id: 2,
      started_at: live.started_at, attach_trace: false, url: "https://example.test/",
      page_title: "Example", viewport: validViewport(), media_key: IDS.draft, bytes_received: 0, chunks: 0,
    }, session);
    await persistRecordingStatus(live, local);
  }
  const onConnect = event<[unknown]>();
  const messages: { type: string; recordingId?: string }[] = [];
  let documentOpen = mode !== "idle";
  let permission = true;
  function sendMessage(message: typeof messages[number]) {
    messages.push(message);
    if (message.type === MSG.recordingReconnect) {
      if (mode === "throw") throw new Error("Runtime unavailable");
      if (mode === "reject") return Promise.reject(new Error("No receiver"));
    }
    return Promise.resolve({ ok: true });
  }
  Object.assign(globalThis, { chrome: {
    storage: { local, session }, runtime: { id, getURL, onConnect, sendMessage },
    offscreen: {
      async hasDocument() { return documentOpen; },
      async closeDocument() { documentOpen = false; },
    },
    permissions: { async remove() { permission = false; return true; } },
  } });
  t.after(() => { Reflect.deleteProperty(globalThis, "chrome"); });
  t.mock.timers.enable({ apis: ["setTimeout"] });
  await import(`../src/background.ts?panel=${encodeURIComponent(t.name)}`);
  await setImmediate();
  if (mode !== "idle") assert.deepEqual(messages.slice(0, 2), [
    { type: RECORDING_PROBE, recordingId: IDS.draft }, { type: MSG.recordingReconnect },
  ]);

  function connect(sender: unknown, name = "atrium-sidepanel") {
    const onDisconnect = event<[]>();
    onConnect.emit({ name, sender, onDisconnect });
    return () => onDisconnect.emit();
  }
  async function checkLive(recovered: boolean) {
    await setImmediate();
    const status = await loadRecordingStatus(local);
    assert.equal(status.state, "recording");
    assert.equal(status.recording_id, IDS.draft);
    assert.equal(status.warnings.includes("service_worker_recovered"), recovered);
    assert.equal((await loadRecordingSession(session))?.recording_id, IDS.draft);
    assert.ok(documentOpen && permission);
    assert.equal(messages.length, 2);
  }
  async function checkCancelled() {
    await setImmediate();
    assert.equal(await loadRecordingSession(session), null);
    assert.deepEqual(await loadRecordingStatus(local), idleRecordingStatus());
    assert.deepEqual((await loadRecordingStore(local)).recordings, []);
    assert.deepEqual(messages.slice(2), [{ type: MSG.offscreenRecordingCancel, recordingId: IDS.draft }]);
    assert.equal(documentOpen, false);
    assert.equal(permission, false);
  }
  return { connect, checkLive, checkCancelled, messages, local, session };
}

test("a positive reconnect reply cannot resume sharing without a verified port", async t => {
  const worker = await boot(t);
  await worker.checkLive(false);
  worker.connect(panel, "unrelated");
  for (const sender of [
    undefined, { ...panel, id: "foreign" }, { ...panel, origin: "https://example.test" },
    { ...panel, tab: { id: 8 } }, { ...panel, frameId: 1 }, { ...panel, url: `${panel.url}#fake` },
    { ...panel, documentLifecycle: "cached" },
  ]) worker.connect(sender);
  await worker.checkLive(false);
  t.mock.timers.tick(2_000);
  await worker.checkCancelled();
});

test("delayed onConnect restores sharing until the last of two windows closes", async t => {
  const worker = await boot(t);
  await worker.checkLive(false);
  const first = worker.connect({ ...panel, documentId: IDS.draft });
  await worker.checkLive(true);
  const second = worker.connect({ ...panel, documentId: IDS.round });
  first();
  t.mock.timers.tick(2_000);
  await worker.checkLive(true);
  second();
  await worker.checkCancelled();
});

test("a port lost before recovery resumes cannot keep sharing alive", async t => {
  const worker = await boot(t);
  const writes = t.mock.method(worker.local, "set");
  worker.connect(panel)();
  await worker.checkCancelled();
  // Even a transient recovery would publish a false live indicator to storage listeners.
  for (const { arguments: [values] } of writes.mock.calls) {
    const status = values[RECORDING_STATE_STORAGE_KEY] as { state: string } | undefined;
    assert.notEqual(status?.state, "recording");
  }
});

for (const mode of ["throw", "reject"] as const) {
  test(`reconnect sendMessage failure cancels live sharing (${mode})`, async t => {
    const worker = await boot(t, mode);
    await worker.checkCancelled();
  });
}

test("idle worker does not probe or wake panels", async t => {
  const worker = await boot(t, "idle");
  t.mock.timers.tick(2_000);
  await setImmediate();
  assert.deepEqual(worker.messages, []);
  assert.equal(await loadRecordingSession(worker.session), null);
  assert.deepEqual(await loadRecordingStatus(worker.local), idleRecordingStatus());
});

test("signed-out panel reconnects only for the worker and refreshes recording state on pageshow", async t => {
  const document = new FakeDocument();
  parseHtmlIntoDocument(readFileSync(new URL("../src/sidepanel/sidepanel.html", import.meta.url), "utf8"), document);
  const events = new FakeDocument();
  const local = createMemoryStorage();
  const onMessage = event<[unknown, unknown, (response: unknown) => void]>();
  const ports = new Set<object>();
  const globals = {
    document, CustomEvent: FakeEvent,
    window: {
      addEventListener: events.addEventListener.bind(events), dispatchEvent: () => true,
      setInterval: () => 1, clearInterval() {}, setTimeout, clearTimeout,
    },
    chrome: {
      storage: { local, onChanged: event() },
      tabs: { async query() { return []; }, onActivated: event(), onUpdated: event() },
      runtime: {
        id, getURL, onMessage,
        connect({ name }: { name: string }) {
          const port = { name, disconnect() { ports.delete(port); } };
          ports.add(port);
          return port;
        },
      },
    },
  };
  Object.assign(globalThis, globals);
  t.after(() => { for (const key of Object.keys(globals)) Reflect.deleteProperty(globalThis, key); });
  await import("../src/sidepanel/sidepanel.ts");
  await setImmediate();
  const indicator = document.getElementById("record-indicator")!;
  assert.equal(indicator.hidden, true, document.getElementById("connection-status")?.textContent);
  const worker = { id, url: getURL("background.js") };
  function request(sender: object) {
    const replies: unknown[] = [];
    onMessage.emit({ type: MSG.recordingReconnect }, sender, reply => replies.push(reply));
    return replies;
  }
  assert.equal(ports.size, 1);
  const initial = [...ports][0]!;
  for (const sender of [panel, { ...worker, tab: { id: 8 } }, { ...worker, id: "foreign" }]) {
    assert.deepEqual(request(sender), []);
    assert.deepEqual([...ports], [initial]);
  }
  assert.deepEqual(request(worker), [{ ok: true }]);
  assert.equal(ports.size, 1);
  assert.ok(!ports.has(initial));
  events.dispatchEvent(new FakeEvent("pagehide"));
  assert.deepEqual(request(worker), []);
  assert.equal(ports.size, 0);
  await persistRecordingStatus(live, local);
  events.dispatchEvent(new FakeEvent("pageshow"));
  await setImmediate();
  assert.equal(ports.size, 1);
  assert.equal(indicator.hidden, false);
  events.dispatchEvent(new FakeEvent("pagehide"));
  assert.equal(ports.size, 0);
});

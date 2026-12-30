import test from "node:test";
import assert from "node:assert/strict";
import { setImmediate } from "node:timers/promises";
import { createQueueScheduler, QUEUE_ALARM } from "../src/background/queue-scheduler.ts";
import { CONFIG_STORAGE_KEY } from "../src/lib/config.ts";
import { QUEUE_STORAGE_KEY, recordUploadFailure, type QueueItem } from "../src/lib/offline.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { BASE_DATE, BASE_TIME, IDS, VALID_PAT } from "./helpers.ts";

const now = BASE_DATE.getTime();
const config = {
  connected: true, server_url: "https://example.test/atrium", token: VALID_PAT,
  project_id: IDS.project, projects: [{ id: IDS.project, role: "member" }],
  profile: { account_id: IDS.user, scopes: ["capture:write"] },
};
const item: QueueItem = {
  draft_id: IDS.draft, status: "queued", attempts: 0, next_retry_at: null,
  project_id: IDS.project, account_id: IDS.user, server_origin: "https://example.test",
  server_path: "/atrium", task_id: null, fingerprint: "a".repeat(64),
  idempotency_key: IDS.round, created_at: BASE_TIME, updated_at: BASE_TIME,
};

function fixture() {
  const storage = createMemoryStorage({
    [CONFIG_STORAGE_KEY]: config, [QUEUE_STORAGE_KEY]: { items: [item] },
  });
  const active = new Map<string, chrome.alarms.AlarmCreateInfo>();
  const created: string[] = [];
  const alarms = {
    async create(name: string, info: chrome.alarms.AlarmCreateInfo) {
      created.push(name);
      active.set(name, info);
    },
    async clear(name: string) { return active.delete(name); },
  } as Pick<typeof chrome.alarms, "create" | "clear">;
  return { storage, alarms, active, created };
}

test("boot arms a repeating alarm before dispatch; concurrent changes and alarms cannot overlap", async t => {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"], now });
  const deps = fixture();
  let release!: () => void;
  const gate = new Promise<void>(resolve => { release = resolve; });
  let calls = 0;
  const scheduler = createQueueScheduler({ ...deps, async flush() {
    calls++;
    await gate;
  } });
  const boot = scheduler.reconcile();
  await setImmediate();
  assert.deepEqual(deps.active.get(QUEUE_ALARM), { when: now + 60_000, periodInMinutes: 1 });
  scheduler.onChanged({ [QUEUE_STORAGE_KEY]: {} }, "local");
  scheduler.onAlarm({ name: QUEUE_ALARM });
  await setImmediate();
  assert.equal(calls, 1);
  release();
  await boot;
  t.mock.timers.tick(59_999);
  await scheduler.reconcile();
  assert.equal(calls, 1);
  scheduler.onAlarm({ name: "unrelated" });
  scheduler.onChanged({ [QUEUE_STORAGE_KEY]: {} }, "session");
  await setImmediate();
  assert.equal(calls, 1);
  t.mock.timers.tick(1);
  scheduler.onAlarm({ name: QUEUE_ALARM });
  await setImmediate();
  assert.equal(calls, 2);
  assert.ok(deps.active.has(QUEUE_ALARM));
});

test("durable deadlines survive worker replacement, short retries use timers and success disarms", async t => {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"], now });
  const deps = fixture();
  let calls = 0;
  const queue = { schema_version: 1 as const, items: [item] };
  const flush = async () => {
    calls++;
    const updated = calls === 3 ? { items: [] } : recordUploadFailure(queue, IDS.draft, {
      retryable: true, error: "offline", retryAfterMs: calls === 1 ? 300_000 : null,
    });
    await deps.storage.set({ [QUEUE_STORAGE_KEY]: updated });
  };
  await createQueueScheduler({ ...deps, flush }).reconcile();
  assert.equal(deps.active.get(QUEUE_ALARM)?.when, now + 300_000);
  const worker = createQueueScheduler({ ...deps, flush });
  t.mock.timers.tick(299_999);
  await worker.reconcile();
  assert.equal(calls, 1);
  t.mock.timers.tick(1);
  worker.onAlarm({ name: QUEUE_ALARM });
  await setImmediate();
  assert.equal(calls, 2);
  t.mock.timers.tick(1_999);
  await setImmediate();
  assert.equal(calls, 2);
  t.mock.timers.tick(1);
  await setImmediate();
  assert.equal(calls, 3);
  assert.equal(deps.active.size, 0);
});

test("only verified pending entries for the selected connection qualify; disconnect clears wakes", async t => {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"], now });
  const deps = fixture();
  let calls = 0;
  const scheduler = createQueueScheduler({ ...deps, async flush() { calls++; } });
  for (const patch of [
    { server_path: undefined }, { server_path: "/other" }, { account_id: null }, { account_id: IDS.round },
    { project_id: IDS.task }, { status: "failed" }, { hold: "edited" }, { task_id: undefined },
    { fingerprint: undefined }, { created_at: "2020-01-01" }, { idempotency_key: "legacy" },
  ]) {
    await deps.storage.set({ [QUEUE_STORAGE_KEY]: { items: [{ ...item, ...patch }] } });
    await scheduler.reconcile();
    assert.equal(deps.active.size, 0);
  }
  assert.equal(calls, 0);
  await deps.storage.set({ [QUEUE_STORAGE_KEY]: { items: [item] } });
  scheduler.onChanged({ [QUEUE_STORAGE_KEY]: {} }, "local");
  await setImmediate();
  assert.equal(calls, 1);
  assert.ok(deps.active.has(QUEUE_ALARM));
  await deps.storage.remove!(CONFIG_STORAGE_KEY);
  scheduler.onChanged({ [CONFIG_STORAGE_KEY]: {} }, "local");
  await setImmediate();
  assert.equal(deps.active.size, 0);
});

test("archived projects and unavailable task grants do not arm retries until access returns", async t => {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"], now });
  const deps = fixture();
  let calls = 0;
  const scheduler = createQueueScheduler({ ...deps, async flush() { calls++; } });
  const task = { ...item, task_id: IDS.task };
  await deps.storage.set({ [QUEUE_STORAGE_KEY]: { items: [task] } });
  const granted = { ...config, profile: { ...config.profile, scopes: ["task:*", "capture:write"] } };
  for (const pair of [config, { ...granted, projects: [{ id: IDS.project, role: "tester" }] },
    { ...granted, projects: [{ id: IDS.project, role: "member", status: "archived" }] }]) {
    await deps.storage.set({ [CONFIG_STORAGE_KEY]: pair });
    await scheduler.reconcile();
    assert.equal(calls, 0);
    assert.equal(deps.active.size, 0);
    assert.deepEqual((await deps.storage.get(QUEUE_STORAGE_KEY))[QUEUE_STORAGE_KEY], { items: [task] });
  }
  await deps.storage.set({ [CONFIG_STORAGE_KEY]: granted });
  await scheduler.reconcile();
  assert.equal(calls, 1);
  assert.equal(deps.active.size, 1);
});

test("without alarms an unchanged failed dispatch waits a minute before retrying", async t => {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"], now });
  const { storage } = fixture();
  let calls = 0;
  await createQueueScheduler({ storage, async flush() {
    calls++;
    throw new Error("unavailable");
  } }).reconcile();
  t.mock.timers.tick(59_999);
  await setImmediate();
  assert.equal(calls, 1);
  t.mock.timers.tick(1);
  await setImmediate();
  assert.equal(calls, 2);
});

test("worker boot routes durable work through the router and disarms when missing media is held", async t => {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"], now });
  const { storage, alarms, active, created } = fixture();
  Object.assign(globalThis, { chrome: {
    runtime: {},
    storage: { local: storage, session: createMemoryStorage() },
    alarms: { ...alarms, onAlarm: { addListener() {} } },
  } });
  await import("../src/background.ts");
  await setImmediate();
  const queue = (await storage.get(QUEUE_STORAGE_KEY))[QUEUE_STORAGE_KEY] as { items: QueueItem[] };
  assert.equal(queue.items[0]?.hold, "missing");
  assert.equal(queue.items[0]?.status, "failed");
  assert.deepEqual(created, [QUEUE_ALARM]);
  assert.equal(active.size, 0);
});

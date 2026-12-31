import test from "node:test";
import assert from "node:assert/strict";
import { emptyQueueStore, enqueueDraft, REPLAY_WINDOW_MS } from "../src/lib/offline.ts";
import { queueItemFor, queueSummaryModel } from "../src/lib/sidepanel-model.ts";
import { renderQueueItems } from "../src/sidepanel/queue-view.ts";
import { FakeDocument } from "./fake-dom.ts";
import { BASE_TIME, IDS, makeDraft } from "./helpers.ts";

const expiry = Date.parse(BASE_TIME) + REPLAY_WINDOW_MS;
const queue = enqueueDraft(emptyQueueStore(), makeDraft(), {
  projectId: IDS.project, serverUrl: "https://atrium.test", now: BASE_TIME,
  fingerprint: "a".repeat(64), taskId: null,
});
const first = queue.items[0]!;

test("expired items neither count toward retries nor supply a mixed queue's countdown", () => {
  const stale = { ...first, status: "retry_wait" as const, next_retry_at: expiry + 1000 };
  const fresh = { ...stale, draft_id: IDS.capture, created_at: new Date(expiry).toISOString(),
    next_retry_at: expiry + 5000 };
  const summary = queueSummaryModel({ ...queue, items: [stale, fresh] }, expiry, "en");
  assert.equal(summary.count, 1);
  assert.equal(summary.nextRetryAt, fresh.next_retry_at);
  assert.match(summary.text, /1 queued · next retry in 5s/);
  assert.match(summary.text, /1 paused/);
  assert.equal(summary.retryEnabled, true);
  assert.equal(queueSummaryModel(queue, expiry, "cs").retryEnabled, false);
});

test("open panel refreshes once at expiry, including edited drafts, without changing stored items", t => {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"], now: expiry - 1 });
  const doc = new FakeDocument();
  Object.assign(globalThis, { document: doc, window: { setTimeout, clearTimeout } });
  t.after(() => {
    Reflect.deleteProperty(globalThis, "document");
    Reflect.deleteProperty(globalThis, "window");
  });
  const container = doc.createElement("div") as unknown as HTMLElement;
  const store = { ...queue, items: [first, { ...first, draft_id: IDS.capture, hold: "edited" as const }] };
  const before = structuredClone(store);
  let renders = 0;
  const refresh = () => {
    renders++;
    renderQueueItems(container, store.items, new Map(), "en", false, () => assert.fail(), refresh);
  };
  refresh();
  refresh();
  assert.match(container.textContent!, /Draft changed/);
  assert.equal(queueItemFor(store, IDS.capture)?.hold, "edited");
  t.mock.timers.tick(1);
  assert.equal(renders, 3);
  assert.equal(container.textContent!.match(/may already have arrived/g)?.length, 2);
  assert.doesNotMatch(container.textContent!, /Queued|send again\./);
  assert.equal(queueItemFor(store, IDS.capture)?.hold, "expired");
  assert.equal(queueItemFor(store, first.draft_id)?.status, "failed");
  assert.deepEqual(store, before);
});

import { CONFIG_STORAGE_KEY, canUploadTo, loadConfig } from "../lib/config.ts";
import {
  QUEUE_STORAGE_KEY, loadQueueStore, queueForConnection, replayHold,
} from "../lib/offline.ts";
import type { StorageAreaLike } from "../lib/storage.ts";

export const QUEUE_ALARM = "atrium.queue.retry";
// Chrome 116 supports a minimum alarm interval of one minute.
const MINUTE = 60_000;

interface SchedulerDeps {
  storage: StorageAreaLike;
  flush(): Promise<unknown>;
  alarms?: Pick<typeof chrome.alarms, "create" | "clear">;
}

export function createQueueScheduler({ storage, flush, alarms }: SchedulerDeps) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let running = false;
  let dirty = false;
  // An unchanged due item can be in flight in the panel or blocked by a transient
  // router failure. Give it a minute, without delaying another draft's retry.
  const deferred = new Map<string, number>();

  async function schedule(at: number | null, due = false) {
    clearTimeout(timer);
    timer = undefined;
    let armed = false;
    try {
      if (at === null) {
        await alarms?.clear(QUEUE_ALARM);
      } else if (alarms) {
        // Replace by name, never clear before creating. Repeat while work is
        // outstanding so a worker killed during a long request still wakes up.
        await alarms.create(QUEUE_ALARM, {
          when: Math.max(Date.now() + MINUTE, at),
          periodInMinutes: 1,
        });
        armed = true;
      }
    } catch {
      // Older/missing APIs: the live worker can still observe retry deadlines.
    }
    if (at !== null && !due) {
      const delay = Math.max(1, at - Date.now());
      if (!armed || delay < MINUTE) timer = setTimeout(reconcile, Math.min(delay, 2_147_483_647));
    }
  }

  async function check() {
    const [queue, config] = await Promise.all([loadQueueStore(storage), loadConfig(storage)]);
    const now = Date.now();
    const pending = queueForConnection(queue, config).items
      .filter(item => item.status !== "failed" && !replayHold(item, now) && canUploadTo(config, item.task_id))
      .map(item => {
        // Re-enqueuing the same request before transport can refresh updated_at.
        const key = `${item.draft_id}:${item.idempotency_key}:${item.status}:${item.next_retry_at}`;
        const deadline = item.status === "queued" ? now : item.next_retry_at ?? now;
        return { key, at: Math.max(deadline, deferred.get(key) ?? 0) };
      });
    for (const key of deferred.keys()) {
      if (!pending.some(item => item.key === key)) deferred.delete(key);
    }
    const earliest = pending.length ? Math.min(...pending.map(item => item.at)) : null;
    const due = earliest !== null && earliest <= now;
    await schedule(earliest, due);
    if (!due || dirty) return;

    try {
      await flush();
    } finally {
      for (const item of pending) {
        if (item.at <= now) deferred.set(item.key, Date.now() + MINUTE);
      }
      dirty = true; // Re-read durable state even if storage events were missed.
    }
  }

  async function reconcile() {
    dirty = true;
    if (running) return;
    running = true;
    try {
      while (dirty) {
        dirty = false;
        try {
          await check();
        } catch {
          if (!dirty) await schedule(Date.now() + MINUTE);
        }
      }
    } finally {
      running = false;
    }
  }

  return {
    reconcile,
    onAlarm({ name }: { name: string }) {
      if (name === QUEUE_ALARM) void reconcile();
    },
    onChanged(changes: Record<string, unknown>, area: string) {
      if (area === "local" && (QUEUE_STORAGE_KEY in changes || CONFIG_STORAGE_KEY in changes)) {
        void reconcile();
      }
    },
  };
}

import { describe, expect, it, vi } from "vitest";

import { AtriumApiError, parseErrorEnvelope, toApiErrorPayload } from "../src/lib/api/errors";
import { NotificationDelivery } from "../src/lib/notifications/delivery";
import {
  badgeSummary,
  containsSecretMarker,
  decideOsNotification,
  deepLinkForRoute,
  genericNotificationCopy,
  isInQuietHours,
  routeForNotification,
} from "../src/lib/notifications/quiet";
import { NotificationsStore } from "../src/lib/notifications/store";
import { createTrayBadgeSyncer } from "../src/lib/notifications/tray";
import {
  normalizeNotification,
  normalizeNotificationPage,
  normalizeNotificationsSnapshot,
  normalizeUnreadCount,
  type NeedsAttentionItem,
  type NotificationsAdapter,
  type NotificationsSnapshot,
  type NotificationView,
} from "../src/lib/notifications/types";
import type { EventEnvelope } from "../src/lib/events/types";
import type { NotificationPreferences } from "../src/lib/runtime/types";
import { createFakeRuntime } from "./helpers/fake-runtime";

const TASK_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03";
const UUID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";

function prefs(overrides: Partial<NotificationPreferences> = {}): NotificationPreferences {
  return {
    enabled: true,
    muted: false,
    do_not_disturb: false,
    quiet_hours_enabled: false,
    quiet_hours_start: "22:00",
    quiet_hours_end: "07:00",
    ...overrides,
  };
}

function notification(overrides: Partial<NotificationView> = {}): NotificationView {
  return {
    id: "n-1",
    kind: "review_ready",
    title: "Review ready",
    summary: "Task awaiting review",
    project_id: UUID,
    task_id: TASK_ID,
    created_at: "2026-12-16T10:00:00.000Z",
    read_at: null,
    ...overrides,
  };
}

function attentionItem(overrides: Partial<NeedsAttentionItem> = {}): NeedsAttentionItem {
  return {
    task_id: TASK_ID,
    title: "Blocked task",
    kind: "implementation",
    status: "blocked",
    priority: 5,
    reasons: ["blocked"],
    detail: "Needs a human",
    ...overrides,
  };
}

function snapshot(overrides: Partial<NotificationsSnapshot> = {}): NotificationsSnapshot {
  return {
    items: [notification()],
    unread_count: 1,
    needs_attention_items: [attentionItem()],
    needs_attention_count: 1,
    ...overrides,
  };
}

function notifyEvent(
  seq: number,
  type: string,
  payload: Record<string, unknown>,
): EventEnvelope {
  return {
    id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${String(seq + 100).padStart(4, "0")}`,
    seq,
    stream_id: "account:acc-1",
    type,
    version: 1,
    project_id: null,
    occurred_at: "2026-12-16T10:01:00.000Z",
    actor: { kind: "system", id: "system" },
    payload,
  };
}

class FakeAdapter implements NotificationsAdapter {
  snapshotValue: NotificationsSnapshot = snapshot();
  markReadResult: NotificationView | null = null;
  failMarkRead = false;
  failMarkAll = false;
  listCalls = 0;
  markReadCalls: string[] = [];
  markAllCalls: Array<string | undefined> = [];
  attentionValue: { items: NeedsAttentionItem[]; count: number } = { items: [], count: 0 };
  failNeedsAttention = false;

  async listNotifications(): Promise<NotificationsSnapshot> {
    this.listCalls += 1;
    return structuredClone(this.snapshotValue);
  }
  async markRead(id: string): Promise<NotificationView | null> {
    this.markReadCalls.push(id);
    if (this.failMarkRead) throw new AtriumApiError({ code: "internal_error", message: "fail", status: 500, retryable: true });
    return this.markReadResult ?? { ...this.snapshotValue.items[0]!, id, read_at: "2026-12-16T10:05:00.000Z" };
  }
  async markAllRead(projectId?: string): Promise<void> {
    this.markAllCalls.push(projectId);
    if (this.failMarkAll) throw new AtriumApiError({ code: "rate_limited", message: "slow down", status: 429, retryable: true });
  }
  async needsAttention(): Promise<{ items: NeedsAttentionItem[]; count: number }> {
    if (this.failNeedsAttention) {
      throw new AtriumApiError({
        code: "dependency_unavailable",
        message: "attention unavailable",
        status: 503,
        retryable: true,
      });
    }
    return structuredClone(this.attentionValue);
  }
}

describe("notification types and normalization", () => {
  it("normalizes server notification pages, unread counts and needs-attention projections", () => {
    const normalized = normalizeNotificationsSnapshot(
      {
        items: [
          {
            id: "n-1",
            account_id: UUID,
            kind: "review_ready",
            title: "  Review\nready  ",
            summary: "S".repeat(400),
            project_id: UUID,
            task_id: TASK_ID,
            created_at: "2026-12-16T10:00:00.000Z",
            unknown_field: "ignored",
          },
          { id: "n-1", kind: "review_ready", title: "Duplicate", summary: "" },
          { id: "n-2", kind: "design_decision_pending", title: "Future", summary: "ok" },
          { id: "n-3", kind: "capture_created", title: "Capture ready", summary: "ok" },
          { id: "n-4", kind: "some.future_kind", title: "Unknown", summary: "ok" },
          { id: "", title: "bad" },
          { id: "n-5", title: "" },
        ],
        next_cursor: "cursor-2",
        has_more: true,
      },
      {
        project_id: UUID,
        generated_at: "2026-12-16T10:00:00.000Z",
        total: 2,
        counts: [{ reason: "blocked", count: 2 }],
        items: [
          {
            task_id: TASK_ID,
            title: "  Blocked task  ",
            kind: "implementation",
            status: "blocked",
            priority: 5,
            reasons: ["blocked", "attempts_exhausted"],
            detail: "Needs a human",
          },
          { task_id: TASK_ID, title: "duplicate" },
        ],
        truncated: false,
      },
      { unread_count: 5 },
    );
    expect(normalized.items).toHaveLength(4);
    expect(normalized.items[0]!.title).toBe("Review ready");
    expect(normalized.items[0]!.summary.length).toBeLessThanOrEqual(300);
    expect(normalized.items[0]!.account_id).toBe(UUID);
    expect(normalized.items[1]!.kind).toBe("design_decision_pending");
    expect(normalized.items[2]!.kind).toBe("capture_created");
    expect(normalized.items[3]!.kind).toBe("unknown");
    expect(normalized.unread_count).toBe(5);
    expect(normalized.needs_attention_items).toHaveLength(1);
    expect(normalized.needs_attention_items[0]).toMatchObject({
      task_id: TASK_ID,
      title: "Blocked task",
      kind: "implementation",
      status: "blocked",
      priority: 5,
      reasons: ["blocked", "attempts_exhausted"],
      detail: "Needs a human",
    });
    expect(normalized.needs_attention_count).toBe(2);
    const page = normalizeNotificationPage({
      items: [{ id: "n-1", kind: "system", title: "System", summary: "ok" }],
      next_cursor: "abc",
      has_more: true,
    });
    expect(page).toMatchObject({ next_cursor: "abc", has_more: true });
    expect(page.items).toHaveLength(1);
    expect(normalizeUnreadCount({ unread_count: 7 })).toBe(7);
    expect(normalizeUnreadCount({})).toBeNull();
    expect(normalizeNotification(null)).toBeNull();
    expect(normalizeNotification({ id: "x", title: "y", kind: "proof-ready" })?.kind).toBe(
      "proof_ready",
    );
  });
});

describe("NotificationsStore", () => {
  it("does not restore hidden notifications after logout or a newer visibility snapshot", async () => {
    for (const clear of [false, true]) {
      const adapter = new FakeAdapter();
      const store = new NotificationsStore(adapter);
      let finish!: (value: NotificationsSnapshot) => void;
      adapter.listNotifications = () => new Promise(resolve => { finish = resolve; });
      const late = store.loadSnapshot(UUID);
      if (clear) store.clear();
      else store.applySnapshot(snapshot({ items: [], unread_count: 0, needs_attention_items: [], needs_attention_count: 0 }));
      finish(snapshot());
      expect(await late).toBeNull();
      expect(store.getState()).toMatchObject({ items: [], unreadCount: 0, needsAttentionCount: 0 });
    }
  });

  it("ignores a late mark-all result after a change of access", async () => {
    const adapter = new FakeAdapter();
    const store = new NotificationsStore(adapter);
    await store.loadSnapshot();
    let finish!: () => void;
    adapter.markAllRead = () => new Promise<void>(resolve => { finish = resolve; });
    const late = store.markAllRead();
    store.clear();
    store.applySnapshot(snapshot({items: [notification({id: "new"})]}));
    finish();
    expect(await late).toBe(false);
    expect(store.getState().items[0]?.read_at).toBeNull();
    expect(store.getState().unreadCount).toBe(1);
  });

  it("keeps the new project's attention when an older list or attention request resolves", async () => {
    const adapter = new FakeAdapter();
    const store = new NotificationsStore(adapter);
    const list = store.loadSnapshot(UUID);
    store.setNeedsAttention([attentionItem({ title: "Current task" })], 3);
    await list;
    expect(store.getState().needsAttentionItems[0]?.title).toBe("Current task");
    expect(store.getState().needsAttentionCount).toBe(3);
    expect(store.getState().items[0]?.title).toBe("Review ready");
    adapter.attentionValue = { items: [attentionItem()], count: 1 };
    const attention = store.loadNeedsAttention(UUID);
    store.clearNeedsAttention();
    await attention;
    expect(store.getState().needsAttentionItems).toEqual([]);
    expect(store.getState().needsAttentionCount).toBe(0);
  });

  it("drops a late read response and never subtracts the same unread item twice", async () => {
    const adapter = new FakeAdapter();
    const store = new NotificationsStore(adapter);
    store.applySnapshot(snapshot());
    const late = store.markRead("n-1");
    store.clear();
    store.applySnapshot(snapshot({ items: [notification({id: "n-2"})] }));
    expect(await late).toBe(false);
    expect(store.getState().unreadCount).toBe(1);
    store.applySnapshot(snapshot({ unread_count: 7 }));
    const current = store.markRead("n-1");
    store.handleRealtimeEvent(notifyEvent(2, "notification.read", { notification_id: "n-1" }));
    expect(await current).toBe(true);
    expect(store.getState().unreadCount).toBe(6);
  });

  it("keeps new live notifications unread while marking an earlier batch read", async () => {
    const store = new NotificationsStore(new FakeAdapter());
    store.applySnapshot(snapshot());
    const pending = store.markAllRead();
    store.ingestLiveNotification(notification({id: "new"}));
    expect(await pending).toBe(true);
    expect(store.getState().items.map(item => [item.id, !!item.read_at])).toEqual([["new", false], ["n-1", true]]);
    expect(store.getState().unreadCount).toBe(1);
  });

  it("applies authoritative snapshots without inventing counts", async () => {
    const adapter = new FakeAdapter();
    adapter.snapshotValue = snapshot({
      items: [notification(), notification({ id: "n-2", read_at: "2026-12-16T09:00:00.000Z" })],
      unread_count: 4,
      needs_attention_count: 3,
    });
    const store = new NotificationsStore(adapter, () => new Date("2026-12-16T10:10:00.000Z"));
    const states: number[] = [];
    store.subscribe((state) => states.push(state.unreadCount));
    await store.loadSnapshot();
    expect(store.getState().status).toBe("ready");
    expect(store.getState().unreadCount).toBe(4);
    expect(store.getState().needsAttentionCount).toBe(3);
    expect(store.getState().items).toHaveLength(2);
    expect(states.at(-1)).toBe(4);
  });

  it("loads needs attention on demand and clears stale attention counts on error", async () => {
    const adapter = new FakeAdapter();
    adapter.attentionValue = { items: [attentionItem()], count: 1 };
    const store = new NotificationsStore(adapter);
    await store.loadNeedsAttention(UUID);
    expect(store.getState().needsAttentionCount).toBe(1);
    expect(store.getState().needsAttentionItems).toHaveLength(1);

    adapter.failNeedsAttention = true;
    await store.loadNeedsAttention(UUID);
    expect(store.getState().needsAttentionCount).toBe(0);
    expect(store.getState().needsAttentionItems).toEqual([]);
    expect(store.getState().errorCode).toBe("dependency_unavailable");
  });

  it("ingests live notifications idempotently, applies read/read_all events and clears", () => {
    const store = new NotificationsStore(new FakeAdapter());
    store.applySnapshot(snapshot());
    const created = store.ingestLiveNotification({
      id: "n-new",
      kind: "proof_ready",
      title: "Proof ready",
      summary: "New proof",
      created_at: "2026-12-16T10:02:00.000Z",
    });
    expect(created.inserted).toBe(true);
    expect(store.getState().unreadCount).toBe(2);
    expect(store.getState().items[0]!.id).toBe("n-new");

    const duplicate = store.ingestLiveNotification({
      id: "n-new",
      kind: "proof_ready",
      title: "Proof ready",
      summary: "Duplicate",
      created_at: "2026-12-16T10:02:00.000Z",
    });
    expect(duplicate.inserted).toBe(false);
    expect(store.getState().unreadCount).toBe(2);
    expect(store.getState().items).toHaveLength(2);

    store.handleRealtimeEvent(
      notifyEvent(2, "notification.read", {
        notification: { ...notification(), read_at: "2026-12-16T10:03:00.000Z" },
      }),
    );
    expect(store.getState().items.find((item) => item.id === "n-1")?.read_at).toBe(
      "2026-12-16T10:03:00.000Z",
    );
    expect(store.getState().unreadCount).toBe(1);

    store.handleRealtimeEvent(
      notifyEvent(3, "notification.created", {
        notification: {
          id: "n-live",
          kind: "needs_attention",
          title: "Needs attention",
          summary: "Blocked",
          created_at: "2026-12-16T10:04:00.000Z",
        },
        needs_attention_count: 4,
      }),
    );
    expect(store.getState().needsAttentionCount).toBe(4);
    expect(store.getState().unreadCount).toBe(2);

    store.handleRealtimeEvent(notifyEvent(4, "notification.read_all", { unread_count: 0 }));
    expect(store.getState().unreadCount).toBe(0);
    expect(store.getState().items.every((item) => item.read_at)).toBe(true);

    store.clear();
    expect(store.getState().items).toEqual([]);
    expect(store.getState().unreadCount).toBe(0);
    expect(store.getState().needsAttentionCount).toBe(0);
    expect(store.getState().status).toBe("idle");
  });

  it("marks read/all via the adapter, persists server state and rolls back on errors", async () => {
    const adapter = new FakeAdapter();
    const store = new NotificationsStore(adapter, () => new Date("2026-12-16T10:10:00.000Z"));
    store.applySnapshot(snapshot());
    expect(await store.markRead("n-1")).toBe(true);
    expect(adapter.markReadCalls).toEqual(["n-1"]);
    expect(store.getState().unreadCount).toBe(0);
    expect(store.getState().items[0]!.read_at).toBe("2026-12-16T10:05:00.000Z");
    expect(await store.markRead("n-1")).toBe(true);

    adapter.failMarkRead = true;
    store.applySnapshot(snapshot());
    expect(await store.markRead("n-1")).toBe(false);
    expect(store.getState().unreadCount).toBe(1);
    expect(store.getState().items[0]!.read_at).toBeNull();
    expect(store.getState().errorCode).toBe("internal_error");

    adapter.failMarkAll = true;
    expect(await store.markAllRead()).toBe(false);
    expect(store.getState().unreadCount).toBe(1);
    adapter.failMarkAll = false;
    expect(await store.markAllRead()).toBe(true);
    expect(adapter.markAllCalls).toContain(undefined);
    expect(store.getState().unreadCount).toBe(0);
  });

  it("reports errors from failed snapshots and keeps prior state", async () => {
    const adapter = new FakeAdapter();
    const store = new NotificationsStore(adapter);
    adapter.listNotifications = async () => {
      throw new AtriumApiError({ code: "dependency_unavailable", message: "down", status: 503, retryable: true });
    };
    await store.loadSnapshot();
    expect(store.getState().status).toBe("error");
    expect(store.getState().errorCode).toBe("dependency_unavailable");
  });

  it("uses the real /me/notifications endpoints, paginates and surfaces errors instead of swallowing 404", async () => {
    const seen: string[] = [];
    const fake = createFakeRuntime({
      initialAuth: "authenticated",
      apiHandler: (request) => {
        seen.push(`${request.method} ${request.path}`);
        if (request.method === "GET" && request.path.startsWith("/api/v1/me/notifications/unread-count")) {
          return { status: 200, body: JSON.stringify({ unread_count: 4 }) };
        }
        if (request.method === "GET" && request.path.startsWith("/api/v1/me/notifications")) {
          if (request.path.includes("cursor=page-2")) {
            return {
              status: 200,
              body: JSON.stringify({
                items: [
                  {
                    id: "n-http-2",
                    kind: "system",
                    title: "Second page",
                    summary: "page two",
                    created_at: "2026-12-16T09:00:00.000Z",
                  },
                ],
                has_more: false,
              }),
            };
          }
          return {
            status: 200,
            body: JSON.stringify({
              items: [
                {
                  id: "n-http",
                  kind: "review_ready",
                  title: "<b>Review</b> ready",
                  summary: "summary",
                  created_at: "2026-12-16T10:00:00.000Z",
                },
              ],
              next_cursor: "page-2",
              has_more: true,
            }),
          };
        }
        if (request.method === "GET" && request.path === `/api/v1/projects/${UUID}/needs-attention`) {
          return {
            status: 200,
            body: JSON.stringify({
              project_id: UUID,
              generated_at: "2026-12-16T10:00:00.000Z",
              total: 1,
              counts: [{ reason: "blocked", count: 1 }],
              items: [
                {
                  task_id: TASK_ID,
                  title: "Blocked task",
                  kind: "implementation",
                  status: "blocked",
                  priority: 5,
                  reasons: ["blocked"],
                  detail: "Needs a human",
                },
              ],
              truncated: false,
            }),
          };
        }
        if (request.method === "POST" && request.path === "/api/v1/me/notifications/n-http/read") {
          return {
            status: 200,
            body: JSON.stringify({
              notification: {
                id: "n-http",
                kind: "review_ready",
                title: "Review ready",
                summary: "summary",
                created_at: "2026-12-16T10:00:00.000Z",
                read_at: "2026-12-16T10:05:00.000Z",
              },
            }),
          };
        }
        if (request.method === "POST" && request.path === "/api/v1/me/notifications/read-all") {
          return { status: 200, body: JSON.stringify({ marked_count: 1 }) };
        }
        return {
          status: 404,
          body: JSON.stringify({ error: { code: "not_found", message: "Not found." } }),
        };
      },
    });
    const { createApiClient } = await import("../src/lib/api/client");
    const { createHttpNotificationsAdapter } = await import("../src/lib/notifications/adapter");
    const client = createApiClient(fake.bridge, () => "profile-test");
    const adapter = createHttpNotificationsAdapter(client);
    const result = await adapter.listNotifications(UUID);
    expect(result.items.map((item) => item.id)).toEqual(["n-http", "n-http-2"]);
    expect(result.items[0]!.title).toBe("<b>Review</b> ready");
    expect(result.unread_count).toBe(4);
    expect(result.needs_attention_items[0]).toMatchObject({
      task_id: TASK_ID,
      title: "Blocked task",
      reasons: ["blocked"],
      detail: "Needs a human",
    });
    expect(result.needs_attention_count).toBe(1);
    const read = await adapter.markRead("n-http");
    expect(read?.read_at).toBe("2026-12-16T10:05:00.000Z");
    await adapter.markAllRead();
    const attention = await adapter.needsAttention(UUID);
    expect(attention).toMatchObject({ count: 1 });
    expect(seen).toContain("GET /api/v1/me/notifications?limit=50");
    expect(seen).toContain("GET /api/v1/me/notifications?limit=50&cursor=page-2");
    expect(seen).toContain("GET /api/v1/me/notifications/unread-count");
    expect(seen).toContain("GET /api/v1/me/notifications/unread-count");
    expect(seen).toContain("POST /api/v1/me/notifications/n-http/read");
    expect(seen).toContain("POST /api/v1/me/notifications/read-all");
    expect(seen).toContain(`GET /api/v1/projects/${UUID}/needs-attention`);
    expect(seen.some((entry) => entry.includes("/api/v1/notifications"))).toBe(false);
    expect(seen.some((entry) => entry.includes("/api/v1/needs-attention"))).toBe(false);

    const wrongProject = createFakeRuntime({
      initialAuth: "authenticated",
      apiHandler: () => ({
        status: 200,
        body: JSON.stringify({ project_id: "another-project", total: 1, items: [
          { task_id: TASK_ID, title: "Another team's pending work", reasons: ["blocked"] },
        ] }),
      }),
    });
    const other = createHttpNotificationsAdapter(createApiClient(wrongProject.bridge, () => "profile-test"));
    await expect(other.needsAttention(UUID)).rejects.toMatchObject({ code: "invalid_server_response" });

    const missing = createFakeRuntime({
      initialAuth: "authenticated",
      apiHandler: () => ({
        status: 404,
        body: JSON.stringify({ error: { code: "not_found", message: "Not found." } }),
      }),
    });
    const missingAdapter = createHttpNotificationsAdapter(
      createApiClient(missing.bridge, () => "profile-test"),
    );
    await expect(missingAdapter.listNotifications()).rejects.toMatchObject({ status: 404 });
  });
});

describe("notification quiet rules and permission fallback", () => {
  it("evaluates quiet hours across midnight and boundaries", () => {
    const overnight = prefs({ quiet_hours_enabled: true, quiet_hours_start: "22:00", quiet_hours_end: "07:00" });
    expect(isInQuietHours(overnight, new Date(2026, 11, 16, 23, 0))).toBe(true);
    expect(isInQuietHours(overnight, new Date(2026, 11, 16, 3, 30))).toBe(true);
    expect(isInQuietHours(overnight, new Date(2026, 11, 16, 7, 0))).toBe(false);
    expect(isInQuietHours(overnight, new Date(2026, 11, 16, 12, 0))).toBe(false);
    expect(isInQuietHours(overnight, new Date(2026, 11, 16, 22, 0))).toBe(true);
    expect(isInQuietHours({ ...overnight, quiet_hours_enabled: false }, new Date(2026, 11, 16, 23, 0))).toBe(false);
    const daytime = prefs({ quiet_hours_enabled: true, quiet_hours_start: "09:00", quiet_hours_end: "17:00" });
    expect(isInQuietHours(daytime, new Date(2026, 11, 16, 12, 0))).toBe(true);
    expect(isInQuietHours(daytime, new Date(2026, 11, 16, 18, 0))).toBe(false);
    expect(isInQuietHours({ ...daytime, quiet_hours_start: "bad" }, new Date(2026, 11, 16, 12, 0))).toBe(false);
  });

  it("decides opt-in, mute, DND, quiet hours, permission fallback and dedupe", () => {
    const now = new Date(2026, 11, 16, 12, 0);
    const seen = new Set<string>(["seen-id"]);
    const base = {
      preferences: prefs(),
      permission: "granted" as const,
      now,
      notificationId: "n-1",
      seenIds: seen,
    };
    expect(decideOsNotification(base)).toEqual({ show: true, reason: "allowed", fallback: false });
    expect(decideOsNotification({ ...base, notificationId: "seen-id" })).toEqual({
      show: false,
      reason: "duplicate",
      fallback: false,
    });
    expect(decideOsNotification({ ...base, eventId: "evt-seen", seenIds: new Set(["event:evt-seen"]) })).toEqual({
      show: false,
      reason: "duplicate",
      fallback: false,
    });
    expect(decideOsNotification({ ...base, preferences: prefs({ enabled: false }) })).toMatchObject({
      show: false,
      reason: "opt_in_off",
      fallback: false,
    });
    expect(decideOsNotification({ ...base, preferences: prefs({ muted: true }) })).toMatchObject({
      show: false,
      reason: "muted",
      fallback: false,
    });
    expect(decideOsNotification({ ...base, preferences: prefs({ do_not_disturb: true }) })).toMatchObject({
      show: false,
      reason: "do_not_disturb",
    });
    expect(
      decideOsNotification({
        ...base,
        preferences: prefs({ quiet_hours_enabled: true }),
        now: new Date(2026, 11, 16, 23, 0),
      }),
    ).toMatchObject({ show: false, reason: "quiet_hours", fallback: false });
    for (const permission of ["denied", "prompt", "unavailable"] as const) {
      const decision = decideOsNotification({ ...base, permission });
      expect(decision.show).toBe(false);
      expect(decision.fallback).toBe(true);
    }
  });

  it("derives bounded generic OS copy from catalogs only", () => {
    const en = (key: string) =>
      ({
        "notifications.kind.review_ready.title": "Review ready",
        "notifications.kind.review_ready.body": "A task is awaiting human review.",
        "notifications.kind.design_decision.title": "Design decision pending",
        "notifications.kind.design_decision.body": "A design variant awaits a human decision.",
        "notifications.kind.unknown.title": "Atrium notification",
        "notifications.kind.unknown.body": "A new Atrium notification is available.",
      })[key] ?? key;
    expect(genericNotificationCopy("review_ready", en)).toEqual({
      title: "Review ready",
      body: "A task is awaiting human review.",
    });
    expect(genericNotificationCopy("bogus" as never, en).title).toBe("Atrium notification");
    expect(containsSecretMarker("atr_pat_TEST_x")).toBe(true);
    expect(containsSecretMarker("Review ready")).toBe(false);
  });

  it("builds validated routes and deep links for notifications", () => {
    const route = routeForNotification(
      notification({ kind: "design_decision", task_id: TASK_ID, run_id: "not-a-uuid" }),
    );
    expect(route.window).toBe("studio");
    expect(route.task_id).toBe(TASK_ID);
    expect(route.run_id).toBeUndefined();
    expect(deepLinkForRoute(route)).toBe(
      `atrium://open?window=studio&project_id=${UUID}&task_id=${TASK_ID}`,
    );
    expect(routeForNotification(notification({ kind: "review_ready", task_id: "bad" })).task_id).toBeUndefined();
    expect(badgeSummary(3, 2).tooltip).toBe("Atrium — 3 unread · 2 needing attention");
    expect(badgeSummary(-5, 12000)).toEqual({ unread: 0, needsAttention: 9999, tooltip: "Atrium — 9999 needing attention" });
  });
});

describe("NotificationDelivery", () => {
  const translate = (key: string, params?: Record<string, string | number>) => {
    const map: Record<string, string> = {
      "notifications.kind.review_ready.title": "Review ready",
      "notifications.kind.review_ready.body": "A task is awaiting human review.",
      "notifications.kind.proof_ready.title": "Proof ready",
      "notifications.kind.proof_ready.body": "New visual proof is ready to compare.",
      "notifications.kind.needs_attention.title": "Needs attention",
      "notifications.kind.needs_attention.body": "A task needs human attention.",
    };
    return map[key] ?? params?.count?.toString() ?? key;
  };

  function setupDelivery(preferences: NotificationPreferences, permission: "granted" | "denied" = "granted") {
    const adapter = new FakeAdapter();
    const store = new NotificationsStore(adapter);
    const fake = createFakeRuntime({ initialAuth: "authenticated", permission });
    const fallback = vi.fn();
    const delivery = new NotificationDelivery({
      store,
      getPreferences: () => preferences,
      native: fake.bridge,
      translate,
      onFallback: fallback,
      now: () => new Date(2026, 11, 16, 12, 0),
      permissionSource: async () => permission,
    });
    return { adapter, store, fake, fallback, delivery };
  }

  it("marks snapshot items as seen so replay/refetch never spams OS notifications", async () => {
    const { store, fake, delivery } = setupDelivery(prefs());
    const snap = snapshot();
    store.applySnapshot(snap);
    delivery.markSnapshotLoaded(snap.items.map((item) => item.id));
    const outcome = await delivery.handleRealtimeEvent(
      notifyEvent(1, "notification.created", { notification: snap.items[0] }),
    );
    expect(outcome.osShown).toBe(false);
    expect(outcome.reason).toBe("duplicate");
    expect(fake.calls.notifications).toHaveLength(0);
  });

  it.each(["granted", "denied"] as const)("cancels a pending %s delivery on access loss", async permission => {
    const { store, fake, fallback, delivery } = setupDelivery(prefs(), permission);
    const pending = delivery.handleRealtimeEvent(notifyEvent(1, "notification.created", {
      notification: notification({ title: "Private notification" }),
    }));
    store.clear();
    const result = await pending;
    expect(result.item).toBeNull();
    expect(fake.calls.notifications).toHaveLength(0);
    expect(fallback).not.toHaveBeenCalled();
  });

  it("shows generic bounded OS summaries for new live notifications and dedupes by id/event", async () => {
    const { store, fake, delivery } = setupDelivery(prefs());
    store.applySnapshot(snapshot({ items: [], unread_count: 0, needs_attention_count: 0 }));
    delivery.markSnapshotLoaded([]);
    const raw = {
      id: "n-secret",
      kind: "review_ready",
      title: "Secret task title with atr_pat_TEST_should_not_leak",
      summary: "Sensitive summary",
      project_id: UUID,
      task_id: TASK_ID,
      created_at: "2026-12-16T10:00:00.000Z",
    };
    const event = notifyEvent(1, "notification.created", { notification: raw });
    const outcome = await delivery.handleRealtimeEvent(event);
    expect(outcome).toMatchObject({ inserted: true, osShown: true, fallback: false });
    expect(fake.calls.notifications).toEqual([
      { title: "Review ready", body: "A task is awaiting human review." },
    ]);
    expect(JSON.stringify(fake.calls.notifications)).not.toContain("atr_pat_");
    expect(JSON.stringify(fake.calls.notifications)).not.toContain("Secret task title");

    // Same event/notification replay does nothing.
    const replay = await delivery.handleRealtimeEvent(event);
    expect(replay.osShown).toBe(false);
    expect(fake.calls.notifications).toHaveLength(1);

    // A duplicate id with a new event id is also ignored.
    const duplicateId = await delivery.handleRealtimeEvent(
      notifyEvent(2, "notification.created", { notification: raw }),
    );
    expect(duplicateId.osShown).toBe(false);
    expect(fake.calls.notifications).toHaveLength(1);
  });

  it("falls back to in-app notifications when permission is denied or OS delivery fails", async () => {
    const denied = setupDelivery(prefs(), "denied");
    denied.store.applySnapshot(snapshot({ items: [], unread_count: 0, needs_attention_count: 0 }));
    const deniedOutcome = await denied.delivery.handleRealtimeEvent(
      notifyEvent(1, "notification.created", {
        notification: notification({ id: "n-denied", task_id: TASK_ID }),
      }),
    );
    expect(deniedOutcome).toMatchObject({ osShown: false, fallback: true, reason: "permission_denied" });
    expect(denied.fallback).toHaveBeenCalledTimes(1);
    expect(denied.fake.calls.notifications).toHaveLength(0);

    const failing = setupDelivery(prefs(), "granted");
    failing.fake.bridge.notificationShow = async () => {
      throw { code: "notification_failed", message: "OS unavailable" };
    };
    failing.store.applySnapshot(snapshot({ items: [], unread_count: 0, needs_attention_count: 0 }));
    const failingOutcome = await failing.delivery.handleRealtimeEvent(
      notifyEvent(1, "notification.created", {
        notification: notification({ id: "n-fail", task_id: TASK_ID }),
      }),
    );
    expect(failingOutcome).toMatchObject({ osShown: false, fallback: true, reason: "show_failed" });
    expect(failing.fallback).toHaveBeenCalledTimes(1);
  });

  it("suppresses OS notifications when opt-in is off, muted, DND or quiet hours", async () => {
    for (const preferences of [
      prefs({ enabled: false }),
      prefs({ muted: true }),
      prefs({ do_not_disturb: true }),
      prefs({ quiet_hours_enabled: true, quiet_hours_start: "11:00", quiet_hours_end: "13:00" }),
    ]) {
      const { store, fake, fallback, delivery } = setupDelivery(preferences);
      store.applySnapshot(snapshot({ items: [], unread_count: 0, needs_attention_count: 0 }));
      const outcome = await delivery.handleRealtimeEvent(
        notifyEvent(1, "notification.created", { notification: notification({ id: "n-quiet" }) }),
      );
      expect(outcome.osShown).toBe(false);
      expect(outcome.fallback).toBe(false);
      expect(fake.calls.notifications).toHaveLength(0);
      expect(fallback).not.toHaveBeenCalled();
      // In-app store still received the notification.
      expect(store.getState().items[0]!.id).toBe("n-quiet");
    }
  });

  it("opens notifications through validated deep links", async () => {
    const { fake, delivery } = setupDelivery(prefs());
    await delivery.openNotification(
      notification({ kind: "design_decision", task_id: TASK_ID, run_id: "bogus" }),
    );
    expect(fake.calls.deepLinkOpen).toHaveLength(1);
    const raw = fake.calls.deepLinkOpen[0]!;
    expect(raw).toMatch(/^atrium:\/\/open\?/);
    expect(raw).toContain("window=studio");
    expect(raw).toContain(`task_id=${TASK_ID}`);
    expect(raw).not.toContain("bogus");
    expect(raw).not.toContain("token");
  });
});

describe("tray badge syncer", () => {
  it("pushes bounded counts only when changed and forces clear on logout", async () => {
    const fake = createFakeRuntime();
    const syncer = createTrayBadgeSyncer(fake.bridge);
    await syncer.sync(2, 1);
    await syncer.sync(2, 1);
    await syncer.sync(-4, 12000);
    await syncer.clear();
    await syncer.clear();
    expect(fake.calls.tray).toEqual([
      { unread: 2, needsAttention: 1 },
      { unread: 0, needsAttention: 9999 },
      { unread: 0, needsAttention: 0 },
      { unread: 0, needsAttention: 0 },
    ]);
  });

  it("retries after a failed push", async () => {
    let fail = true;
    const calls: Array<[number, number]> = [];
    const syncer = createTrayBadgeSyncer({
      traySetBadge: async (unread, attention) => {
        calls.push([unread, attention]);
        if (fail) throw new Error("tray unavailable");
        return { unread, needs_attention: attention };
      },
    });
    await syncer.sync(1, 1);
    fail = false;
    await syncer.sync(1, 1);
    expect(calls).toEqual([
      [1, 1],
      [1, 1],
    ]);
    expect(syncer.lastPushed()).toBe("1:1");
  });
});

describe("error envelope helpers", () => {
  it("parses server errors and normalizes thrown values without leaking tokens", () => {
    const parsed = parseErrorEnvelope(
      JSON.stringify({ error: { code: "invalid_token", message: "Token is invalid.", request_id: "r1" } }),
      401,
    );
    expect(parsed).toMatchObject({ code: "invalid_token", status: 401, request_id: "r1" });
    expect(toApiErrorPayload(new Error("x"))).toMatchObject({ code: "request_failed" });
    expect(toApiErrorPayload({ code: "network_error", message: "Down", retryable: true })).toMatchObject({
      code: "network_error",
      retryable: true,
    });
    const fallback = parseErrorEnvelope("<html>oops</html>", 500);
    expect(fallback.code).toBe("internal_error");
    expect(fallback.message).not.toContain("html");
  });
});

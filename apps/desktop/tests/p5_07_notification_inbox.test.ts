import { expect, it, vi } from "vitest";
import { NotificationsStore } from "../src/lib/notifications/store";
import type { NotificationsSnapshot, NotificationView } from "../src/lib/notifications/types";

const old: NotificationView = {
  id: "old", title: "Proof", summary: "", kind: "proof_ready", project_id: "one",
  created_at: "2026-12-30T12:00:00Z", read_at: null,
};
const incoming = { ...old, id: "new", title: "Reply", project_id: "two" };
const read = { ...old, read_at: "2026-12-30T12:01:00Z" };
function snapshot(...items: NotificationView[]): NotificationsSnapshot {
  return { items, unread_count: items.filter(item => !item.read_at).length,
    needs_attention_items: [], needs_attention_count: 0 };
}

it.each(["single", "all"])("keeps the ids-only notification reload across mark-read (%s)", async mode => {
  const listNotifications = vi.fn(async () => snapshot(incoming, read));
  const store = new NotificationsStore({
    listNotifications, markRead: async () => read, markAllRead: async () => {},
    needsAttention: async () => ({ items: [], count: 0 }),
  });
  store.applySnapshot(snapshot(old));
  const pending = mode === "single" ? store.markRead(old.id) : store.markAllRead();
  // RuntimeShell starts this account-only GET when notification.created has no inline row.
  const reload = store.beginSnapshot(true);
  store.setNeedsAttention([], 3);
  await pending;
  reload.apply(snapshot(incoming, old));
  await vi.waitFor(() => expect(store.getState()).toMatchObject({
    items: [incoming, read], unreadCount: 1, needsAttentionCount: 3,
  }));
});

it("reconciles an account snapshot that landed before the read response, but never after logout", async () => {
  const listNotifications = vi.fn(async () => snapshot(incoming, read));
  const store = new NotificationsStore({
    listNotifications, markRead: async () => read, markAllRead: async () => {},
    needsAttention: async () => ({ items: [], count: 0 }),
  });
  store.applySnapshot(snapshot(old));
  const pending = store.markRead(old.id);
  store.beginSnapshot(true).apply(snapshot(incoming, old));
  await pending;
  await vi.waitFor(() => expect(store.getState()).toMatchObject({ items: [incoming, read], unreadCount: 1 }));
  const late = store.markAllRead();
  store.clear();
  store.beginSnapshot(true).apply(snapshot());
  await late;
  expect(store.getState()).toMatchObject({ items: [], unreadCount: 0 });
  expect(listNotifications).toHaveBeenCalledTimes(1);
});

/**
 * Notifications store: list/unread/needs-attention state reconciled from the shared server
 * snapshot and account-stream events. Counts come from server snapshots (or are adjusted by
 * unique server notification objects on live events) and are refetched on reconnect/reset;
 * logout/revocation clears everything.
 */

import type { EventEnvelope } from "../events/types";
import type {
  NeedsAttentionItem,
  NotificationsAdapter,
  NotificationsSnapshot,
  NotificationView,
} from "./types";
import { normalizeNotification } from "./types";

export type NotificationsStatus = "idle" | "loading" | "ready" | "error";

export interface NotificationsState {
  status: NotificationsStatus;
  items: NotificationView[];
  unreadCount: number;
  needsAttentionItems: NeedsAttentionItem[];
  needsAttentionCount: number;
  errorCode: string | null;
  lastLoadedAt: string | null;
}

export interface LiveIngestResult {
  inserted: boolean;
  item: NotificationView | null;
}

export type NotificationsListener = (state: NotificationsState) => void;

export const INITIAL_NOTIFICATIONS_STATE: NotificationsState = {
  status: "idle",
  items: [],
  unreadCount: 0,
  needsAttentionItems: [],
  needsAttentionCount: 0,
  errorCode: null,
  lastLoadedAt: null,
};

function errorCodeFrom(error: unknown): string {
  if (error && typeof error === "object" && "code" in error) {
    const code = (error as { code?: unknown }).code;
    if (typeof code === "string" && code.length > 0) return code;
  }
  return "notifications_error";
}

export class NotificationsStore {
  private readonly adapter: NotificationsAdapter;
  private readonly now: () => Date;
  private readonly listeners = new Set<NotificationsListener>();
  private state: NotificationsState = { ...INITIAL_NOTIFICATIONS_STATE };
  private projectId: string | undefined;
  private needsAttentionRequestId = 0;

  constructor(adapter: NotificationsAdapter, now: () => Date = () => new Date()) {
    this.adapter = adapter;
    this.now = now;
  }

  getState(): NotificationsState {
    return this.state;
  }

  subscribe(listener: NotificationsListener): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private setState(next: Partial<NotificationsState>): void {
    this.state = { ...this.state, ...next };
    for (const listener of this.listeners) listener(this.state);
  }

  /** Marks the store as errored without inventing or clearing counts. */
  setError(errorCode: string): void {
    this.setState({ status: "error", errorCode });
  }

  /** Loads the authoritative server snapshot (notifications + needs-attention). */
  async loadSnapshot(projectId?: string): Promise<NotificationsSnapshot | null> {
    this.projectId = projectId;
    this.setState({ status: this.state.status === "idle" ? "loading" : this.state.status });
    try {
      const snapshot = await this.adapter.listNotifications(projectId);
      this.applySnapshot(snapshot);
      return snapshot;
    } catch (error) {
      this.setState({ status: "error", errorCode: errorCodeFrom(error) });
      return null;
    }
  }

  /** Applies an authoritative project-scoped needs-attention projection (e.g. shared query data). */
  setNeedsAttention(items: NeedsAttentionItem[], count: number): void {
    this.setState({
      needsAttentionItems: [...items],
      needsAttentionCount: Math.max(0, Math.trunc(count)),
    });
  }

  /** Clears needs-attention state without touching unrelated notifications (project switch/error). */
  clearNeedsAttention(): void {
    this.setState({ needsAttentionItems: [], needsAttentionCount: 0 });
  }

  /** Refreshes only the project-scoped needs-attention projection. */
  async loadNeedsAttention(projectId?: string): Promise<void> {
    const requestId = ++this.needsAttentionRequestId;
    try {
      const result = await this.adapter.needsAttention(projectId);
      if (requestId !== this.needsAttentionRequestId) return;
      this.setNeedsAttention(result.items, result.count);
    } catch (error) {
      if (requestId !== this.needsAttentionRequestId) return;
      // Never leave a stale project-scoped attention count on screen after a failed load.
      this.setState({
        needsAttentionItems: [],
        needsAttentionCount: 0,
        errorCode: errorCodeFrom(error),
      });
    }
  }

  /** Applies an authoritative server snapshot; server counts are never overridden by local math. */
  applySnapshot(snapshot: NotificationsSnapshot): void {
    const seen = new Set<string>();
    const items = snapshot.items.filter((item) => {
      if (seen.has(item.id)) return false;
      seen.add(item.id);
      return true;
    });
    this.setState({
      status: "ready",
      items,
      unreadCount: Math.max(0, Math.trunc(snapshot.unread_count)),
      needsAttentionItems: [...snapshot.needs_attention_items],
      needsAttentionCount: Math.max(0, Math.trunc(snapshot.needs_attention_count)),
      errorCode: null,
      lastLoadedAt: this.now().toISOString(),
    });
  }

  /** Ingests a live `notification.created` object idempotently by notification id. */
  ingestLiveNotification(raw: unknown): LiveIngestResult {
    const item = normalizeNotification(raw);
    if (!item) return { inserted: false, item: null };
    const existing = this.state.items.find((entry) => entry.id === item.id);
    if (existing) {
      // Update read state only if the server row carries newly authoritative data.
      if (!existing.read_at && item.read_at) {
        const items = this.state.items.map((entry) =>
          entry.id === item.id ? { ...entry, ...item } : entry,
        );
        const unreadCount = Math.max(
          0,
          this.state.unreadCount - (existing.read_at ? 0 : 1),
        );
        this.setState({ items, unreadCount });
      }
      return { inserted: false, item: existing };
    }
    const items = [item, ...this.state.items];
    this.setState({
      status: this.state.status === "idle" ? "ready" : this.state.status,
      items,
      unreadCount: item.read_at ? this.state.unreadCount : this.state.unreadCount + 1,
      errorCode: null,
    });
    return { inserted: true, item };
  }

  /** Applies a notification/realtime event to the store (returns ingested item for delivery). */
  handleRealtimeEvent(event: EventEnvelope): LiveIngestResult {
    if (event.type === "notification.created") {
      const raw = event.payload.notification ?? event.payload;
      const result = this.ingestLiveNotification(raw);
      if (
        typeof event.payload.needs_attention_count === "number" &&
        Number.isFinite(event.payload.needs_attention_count)
      ) {
        this.setState({
          needsAttentionCount: Math.max(0, Math.trunc(event.payload.needs_attention_count)),
        });
      } else if (
        typeof event.payload.unread_count === "number" &&
        Number.isFinite(event.payload.unread_count) &&
        result.inserted
      ) {
        this.setState({ unreadCount: Math.max(0, Math.trunc(event.payload.unread_count)) });
      }
      return result;
    }
    if (event.type === "notification.read" || event.type === "notification.updated") {
      const raw = event.payload.notification ?? event.payload;
      const normalized = normalizeNotification(raw);
      const id =
        normalized?.id ??
        (typeof event.payload.notification_id === "string"
          ? event.payload.notification_id
          : null);
      if (id) {
        const existing = this.state.items.find((item) => item.id === id);
        if (existing) {
          const updated = normalized ?? { ...existing, read_at: this.now().toISOString() };
          const items = this.state.items.map((item) => (item.id === id ? updated : item));
          const wasUnread = !existing.read_at;
          const unreadDelta = wasUnread && updated.read_at ? -1 : 0;
          this.setState({
            items,
            unreadCount:
              typeof event.payload.unread_count === "number" &&
              Number.isFinite(event.payload.unread_count)
                ? Math.max(0, Math.trunc(event.payload.unread_count))
                : Math.max(0, this.state.unreadCount + unreadDelta),
          });
        }
      }
      return { inserted: false, item: null };
    }
    if (event.type === "notification.read_all") {
      const projectId =
        typeof event.payload.project_id === "string" ? event.payload.project_id : null;
      const readAt = this.now().toISOString();
      const items = this.state.items.map((item) =>
        !item.read_at && (!projectId || item.project_id === projectId)
          ? { ...item, read_at: readAt }
          : item,
      );
      const unreadCount =
        typeof event.payload.unread_count === "number" &&
        Number.isFinite(event.payload.unread_count)
          ? Math.max(0, Math.trunc(event.payload.unread_count))
          : items.filter((item) => !item.read_at).length;
      this.setState({ items, unreadCount });
      return { inserted: false, item: null };
    }
    return { inserted: false, item: null };
  }

  /** Marks one notification read on the server, then updates state; errors keep prior state. */
  async markRead(notificationId: string): Promise<boolean> {
    const existing = this.state.items.find((item) => item.id === notificationId);
    if (!existing) return false;
    if (existing.read_at) return true;
    try {
      const updated = await this.adapter.markRead(notificationId);
      const readAt = updated?.read_at ?? this.now().toISOString();
      const items = this.state.items.map((item) =>
        item.id === notificationId
          ? { ...item, ...(updated ?? {}), read_at: readAt }
          : item,
      );
      this.setState({
        items,
        unreadCount: Math.max(0, this.state.unreadCount - 1),
        errorCode: null,
      });
      return true;
    } catch (error) {
      this.setState({ errorCode: errorCodeFrom(error) });
      return false;
    }
  }

  /** Marks all notifications read on the server (optionally per project). */
  async markAllRead(projectId?: string): Promise<boolean> {
    try {
      await this.adapter.markAllRead(projectId);
      const readAt = this.now().toISOString();
      const items = this.state.items.map((item) =>
        !item.read_at && (!projectId || item.project_id === projectId)
          ? { ...item, read_at: readAt }
          : item,
      );
      this.setState({
        items,
        unreadCount: items.filter((item) => !item.read_at).length,
        errorCode: null,
      });
      return true;
    } catch (error) {
      this.setState({ errorCode: errorCodeFrom(error) });
      return false;
    }
  }

  /** Clears state on logout/profile switch/revocation. */
  clear(): void {
    this.projectId = undefined;
    this.needsAttentionRequestId += 1;
    this.setState({ ...INITIAL_NOTIFICATIONS_STATE });
  }

  /** Current project scope (if any) for refresh after reconnect. */
  getProjectId(): string | undefined {
    return this.projectId;
  }
}

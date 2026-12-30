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
  private snapshotRequestId = 0;
  private accountSnapshotId = -1;
  private listRevision = 0;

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

  /** REST refresh and stream recovery share one order, including their failures.
   * The shell gets project attention from its own query, independently of account events. */
  beginSnapshot(accountOnly = false) {
    const request = ++this.snapshotRequestId;
    if (accountOnly) this.accountSnapshotId = request;
    const attention = this.needsAttentionRequestId;
    this.setState({ status: this.state.status === "idle" ? "loading" : this.state.status });
    return {
      apply: (snapshot: NotificationsSnapshot) => {
        if (request !== this.snapshotRequestId) return null;
        const keepAttention = accountOnly || attention !== this.needsAttentionRequestId;
        this.replaceSnapshot(snapshot, !keepAttention, accountOnly);
        return snapshot;
      },
      fail: (error: unknown) => {
        if (request === this.snapshotRequestId) this.setError(errorCodeFrom(error));
      },
    };
  }

  /** Loads the authoritative server snapshot (notifications + needs-attention). */
  async loadSnapshot(projectId?: string): Promise<NotificationsSnapshot | null> {
    if (this.projectId !== projectId) this.clearNeedsAttention();
    this.projectId = projectId;
    const request = this.beginSnapshot();
    try {
      return request.apply(await this.adapter.listNotifications(projectId));
    } catch (error) {
      request.fail(error);
      return null;
    }
  }

  /** Applies an authoritative project-scoped needs-attention projection (e.g. shared query data). */
  setNeedsAttention(items: NeedsAttentionItem[], count: number): void {
    ++this.needsAttentionRequestId;
    this.setState({
      needsAttentionItems: [...items],
      needsAttentionCount: Math.max(0, Math.trunc(count)),
    });
  }

  /** Clears needs-attention state without touching unrelated notifications (project switch/error). */
  clearNeedsAttention(): void {
    this.setNeedsAttention([], 0);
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
    this.replaceSnapshot(snapshot, true);
  }

  private replaceSnapshot(snapshot: NotificationsSnapshot, replaceAttention: boolean, accountOnly = false): void {
    ++this.snapshotRequestId;
    if (!accountOnly) ++this.listRevision;
    if (replaceAttention) ++this.needsAttentionRequestId;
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
      ...(replaceAttention ? {
        needsAttentionItems: [...snapshot.needs_attention_items],
        needsAttentionCount: Math.max(0, Math.trunc(snapshot.needs_attention_count)),
      } : {}),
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
        ++this.snapshotRequestId;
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
    ++this.snapshotRequestId;
    this.setState({
      status: "ready",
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
        ++this.needsAttentionRequestId;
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
          ++this.snapshotRequestId;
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
      ++this.snapshotRequestId;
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

  // An ids-only notification.created starts a GET, not a local insertion. If that
  // GET overlaps a write, neither its page nor its separately fetched unread
  // count is guaranteed current. Order a fresh account-only read after the POST.
  private async refreshAfterRead(): Promise<boolean> {
    const request = this.beginSnapshot(true);
    try {
      return request.apply(await this.adapter.listNotifications()) !== null;
    } catch (error) {
      request.fail(error);
      return false;
    }
  }

  /** Marks one notification read on the server, then updates state; errors keep prior state. */
  async markRead(notificationId: string): Promise<boolean> {
    const existing = this.state.items.find((item) => item.id === notificationId);
    if (!existing) return false;
    if (existing.read_at) return true;
    const revision = this.listRevision;
    const snapshot = this.snapshotRequestId;
    try {
      const updated = await this.adapter.markRead(notificationId);
      if (revision !== this.listRevision || (updated && updated.id !== notificationId)) return false;
      if (this.accountSnapshotId >= snapshot) return this.refreshAfterRead();
      if (this.state.items.find(item => item.id === notificationId)?.read_at) return true;
      ++this.snapshotRequestId;
      const readAt = updated?.read_at ?? this.now().toISOString();
      const items = this.state.items.map((item) =>
        item.id === notificationId
          ? { ...item, read_at: readAt }
          : item,
      );
      this.setState({
        items,
        unreadCount: Math.max(0, this.state.unreadCount - 1),
        errorCode: null,
      });
      return true;
    } catch (error) {
      if (revision === this.listRevision) this.setState({ errorCode: errorCodeFrom(error) });
      return false;
    }
  }

  /** Marks all notifications read on the server (optionally per project). */
  async markAllRead(projectId?: string): Promise<boolean> {
    const revision = this.listRevision;
    const snapshot = this.snapshotRequestId;
    const batch = new Set(this.state.items.map(item => item.id));
    try {
      await this.adapter.markAllRead(projectId);
      if (revision !== this.listRevision) return false;
      if (this.accountSnapshotId >= snapshot) return this.refreshAfterRead();
      ++this.snapshotRequestId;
      const readAt = this.now().toISOString();
      const items = this.state.items.map((item) =>
        batch.has(item.id) && !item.read_at && (!projectId || item.project_id === projectId)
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
      if (revision === this.listRevision) this.setState({ errorCode: errorCodeFrom(error) });
      return false;
    }
  }

  /** Clears state on logout/profile switch/revocation. */
  clear(): void {
    ++this.snapshotRequestId;
    ++this.listRevision;
    this.projectId = undefined;
    this.needsAttentionRequestId += 1;
    this.setState({ ...INITIAL_NOTIFICATIONS_STATE });
  }

  /** Current project scope (if any) for refresh after reconnect. */
  getProjectId(): string | undefined {
    return this.projectId;
  }
}

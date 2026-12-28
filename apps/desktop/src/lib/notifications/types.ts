/**
 * Notification wire/view types.
 *
 * Mirrors the server contract (`crates/atrium-contracts/src/visual.rs`):
 * - `GET /api/v1/me/notifications` -> `{ items, next_cursor?, has_more }`
 * - `GET /api/v1/me/notifications/unread-count` -> `{ unread_count }`
 * - `POST /api/v1/me/notifications/{id}/read` -> `{ notification }`
 * - `POST /api/v1/me/notifications/read-all` -> `{ marked_count }`
 * - `GET /api/v1/projects/{project_id}/needs-attention` -> NeedsAttentionView
 *
 * Field names keep wire snake_case. No notification payload may contain secrets; UI summaries
 * are bounded.
 */

export const NOTIFICATION_KINDS = [
  "review_ready",
  "needs_attention",
  "agent_finished",
  "proof_ready",
  "comment_reply",
  "design_decision",
  "design_decision_pending",
  "capture_created",
  "system",
] as const;

export type KnownNotificationKind = (typeof NOTIFICATION_KINDS)[number];
export type NotificationKind = KnownNotificationKind | "unknown";

export interface NotificationView {
  id: string;
  kind: NotificationKind;
  /** Server-generated plain-text title (rendered as text, never HTML). */
  title: string;
  /** Server-generated plain-text summary (rendered as text, never HTML). */
  summary: string;
  account_id?: string;
  project_id?: string | null;
  task_id?: string | null;
  run_id?: string | null;
  round_id?: string | null;
  study_id?: string | null;
  capture_id?: string | null;
  created_at: string;
  read_at?: string | null;
}

/** One item from `NeedsAttentionItemView` (title/detail/reasons are bounded by the server). */
export interface NeedsAttentionItem {
  task_id: string;
  title: string;
  kind?: string;
  status?: string;
  priority?: number;
  /** Distinct server-side needs-attention reason keys. */
  reasons: string[];
  detail?: string;
}

export interface NotificationsSnapshot {
  items: NotificationView[];
  /** Authoritative unread count from the server snapshot or unread-count endpoint. */
  unread_count: number;
  needs_attention_items: NeedsAttentionItem[];
  needs_attention_count: number;
}

export interface NotificationsPageResponse {
  items?: unknown;
  next_cursor?: unknown;
  has_more?: unknown;
}

export interface NormalizedNotificationPage {
  items: NotificationView[];
  next_cursor?: string;
  has_more: boolean;
}

export interface NotificationUnreadCountResponse {
  unread_count?: unknown;
}

export interface NeedsAttentionResponse {
  project_id?: unknown;
  generated_at?: unknown;
  total?: unknown;
  counts?: unknown;
  items?: unknown;
  truncated?: unknown;
}

/** Check the wire envelope before normalization discards the project id. */
export function isProjectAttention(data: NeedsAttentionResponse | null | undefined, projectId: string): boolean {
  return data?.project_id === projectId && Array.isArray(data.items);
}

/** Injectable notifications adapter (server HTTP adapter or test fake). */
export interface NotificationsAdapter {
  listNotifications(projectId?: string): Promise<NotificationsSnapshot>;
  markRead(notificationId: string): Promise<NotificationView | null>;
  markAllRead(projectId?: string): Promise<void>;
  needsAttention(projectId?: string): Promise<{ items: NeedsAttentionItem[]; count: number }>;
}

export const EMPTY_NOTIFICATIONS_SNAPSHOT: NotificationsSnapshot = {
  items: [],
  unread_count: 0,
  needs_attention_items: [],
  needs_attention_count: 0,
};

export function normalizeNotificationKind(raw: unknown): NotificationKind {
  if (typeof raw === "string" && (NOTIFICATION_KINDS as readonly string[]).includes(raw)) {
    return raw as KnownNotificationKind;
  }
  // Tolerate common server naming variants without inventing state.
  if (typeof raw === "string") {
    const normalized = raw.replace(/[.\-\s]/g, "_");
    if ((NOTIFICATION_KINDS as readonly string[]).includes(normalized)) {
      return normalized as KnownNotificationKind;
    }
  }
  return "unknown";
}

function boundedText(raw: unknown, maxChars: number): string {
  if (typeof raw !== "string") return "";
  const cleaned = raw.replace(/[\u0000-\u001f\u007f]/g, " ").replace(/\s+/g, " ").trim();
  return cleaned.length > maxChars ? `${cleaned.slice(0, maxChars - 1)}…` : cleaned;
}

function optionalId(raw: unknown): string | null | undefined {
  if (raw === null) return null;
  if (typeof raw === "string" && raw.length > 0 && raw.length <= 128) return raw;
  return undefined;
}

/** Tolerant normalizer for a server notification row; ignores unknown fields. */
export function normalizeNotification(raw: unknown): NotificationView | null {
  if (!raw || typeof raw !== "object") return null;
  const record = raw as Record<string, unknown>;
  if (typeof record.id !== "string" || record.id.length === 0 || record.id.length > 128) {
    return null;
  }
  const title = boundedText(record.title, 160);
  if (!title) return null;
  const summary = boundedText(record.summary, 300);
  const createdAt =
    typeof record.created_at === "string" && record.created_at.length > 0
      ? record.created_at
      : new Date(0).toISOString();
  const readAt =
    typeof record.read_at === "string" && record.read_at.length > 0 ? record.read_at : null;
  return {
    id: record.id,
    kind: normalizeNotificationKind(record.kind ?? record.notification_type),
    title,
    summary,
    ...(typeof record.account_id === "string" ? { account_id: record.account_id } : {}),
    project_id: optionalId(record.project_id),
    task_id: optionalId(record.task_id),
    run_id: optionalId(record.run_id),
    round_id: optionalId(record.round_id),
    study_id: optionalId(record.study_id),
    capture_id: optionalId(record.capture_id),
    created_at: createdAt,
    read_at: readAt,
  };
}

export function normalizeNotificationPage(raw: unknown): NormalizedNotificationPage {
  const record =
    raw && typeof raw === "object" && !Array.isArray(raw)
      ? (raw as Record<string, unknown>)
      : {};
  const rawItems = Array.isArray(record.items)
    ? record.items
    : Array.isArray(raw)
      ? raw
      : [];
  const seen = new Set<string>();
  const items: NotificationView[] = [];
  for (const itemRaw of rawItems) {
    const item = normalizeNotification(itemRaw);
    if (!item || seen.has(item.id)) continue;
    seen.add(item.id);
    items.push(item);
  }
  const nextCursor =
    typeof record.next_cursor === "string" && record.next_cursor.length > 0
      ? record.next_cursor
      : undefined;
  const hasMore =
    typeof record.has_more === "boolean" ? record.has_more : nextCursor !== undefined;
  return {
    items,
    ...(nextCursor ? { next_cursor: nextCursor } : {}),
    has_more: hasMore,
  };
}

export function normalizeUnreadCount(raw: unknown): number | null {
  let value: unknown = raw;
  if (raw && typeof raw === "object" && !Array.isArray(raw)) {
    value = (raw as Record<string, unknown>).unread_count;
  }
  if (typeof value === "number" && Number.isFinite(value)) {
    return Math.max(0, Math.trunc(value));
  }
  return null;
}

export function normalizeNeedsAttentionItem(raw: unknown): NeedsAttentionItem | null {
  if (!raw || typeof raw !== "object") return null;
  const record = raw as Record<string, unknown>;
  if (typeof record.task_id !== "string" || record.task_id.length === 0) return null;
  let reasons: string[] = [];
  if (Array.isArray(record.reasons)) {
    const seen = new Set<string>();
    for (const rawReason of record.reasons) {
      if (typeof rawReason !== "string" || rawReason.length === 0) continue;
      const reason = rawReason.slice(0, 80);
      if (seen.has(reason)) continue;
      seen.add(reason);
      reasons.push(reason);
    }
  } else if (typeof record.reason === "string" && record.reason.length > 0) {
    reasons = [record.reason.slice(0, 80)];
  }
  if (reasons.length === 0) reasons = ["needs_attention"];
  const detail =
    typeof record.detail === "string"
      ? boundedText(record.detail, 500)
      : typeof record.summary === "string"
        ? boundedText(record.summary, 500)
        : "";
  return {
    task_id: record.task_id,
    title: boundedText(record.title ?? record.summary, 200),
    ...(typeof record.kind === "string" && record.kind.length > 0 ? { kind: record.kind } : {}),
    ...(typeof record.status === "string" && record.status.length > 0
      ? { status: record.status }
      : {}),
    ...(typeof record.priority === "number" && Number.isFinite(record.priority)
      ? { priority: Math.trunc(record.priority) }
      : {}),
    reasons,
    ...(detail ? { detail } : {}),
  };
}

/** Normalizes the server NeedsAttentionView projection (`GET /projects/{id}/needs-attention`). */
export function normalizeNeedsAttentionView(raw: unknown): {
  items: NeedsAttentionItem[];
  count: number;
} {
  const record =
    raw && typeof raw === "object" && !Array.isArray(raw)
      ? (raw as Record<string, unknown>)
      : {};
  const rawItems = Array.isArray(record.items) ? record.items : [];
  const items: NeedsAttentionItem[] = [];
  const seen = new Set<string>();
  for (const itemRaw of rawItems) {
    const item = normalizeNeedsAttentionItem(itemRaw);
    if (!item || seen.has(item.task_id)) continue;
    seen.add(item.task_id);
    items.push(item);
  }
  let count = items.length;
  const total = record.total;
  if (typeof total === "number" && Number.isFinite(total)) {
    count = Math.max(0, Math.trunc(total));
  } else if (
    typeof record.needs_attention_count === "number" &&
    Number.isFinite(record.needs_attention_count)
  ) {
    count = Math.max(0, Math.trunc(record.needs_attention_count));
  } else if (Array.isArray(record.counts)) {
    let sum = 0;
    for (const entry of record.counts) {
      if (entry && typeof entry === "object") {
        const value = (entry as Record<string, unknown>).count;
        if (typeof value === "number" && Number.isFinite(value)) sum += Math.trunc(value);
      }
    }
    count = Math.max(0, sum);
  } else if (record.counts && typeof record.counts === "object") {
    const entryCounts = Object.values(record.counts as Record<string, unknown>);
    if (entryCounts.every((value) => typeof value === "number")) {
      count = Math.max(
        0,
        Math.trunc(entryCounts.reduce((sum, value) => sum + Number(value), 0)),
      );
    }
  }
  return { items, count };
}

/** Tolerant snapshot normalization for the server notification page/unread/needs-attention shapes. */
export function normalizeNotificationsSnapshot(
  notificationsBody: unknown,
  needsAttentionBody?: unknown,
  unreadCountBody?: unknown,
): NotificationsSnapshot {
  const notificationRecord =
    notificationsBody && typeof notificationsBody === "object"
      ? (notificationsBody as Record<string, unknown>)
      : {};
  const page = normalizeNotificationPage(notificationsBody);
  const derivedUnread = page.items.filter((item) => !item.read_at).length;
  const explicitUnread = normalizeUnreadCount(unreadCountBody);
  const embeddedUnread =
    typeof notificationRecord.unread_count === "number"
      ? normalizeUnreadCount(notificationsBody)
      : null;
  const unreadCount = explicitUnread ?? embeddedUnread ?? derivedUnread;
  const attention = normalizeNeedsAttentionView(needsAttentionBody);
  return {
    items: page.items,
    unread_count: unreadCount,
    needs_attention_items: attention.items,
    needs_attention_count: attention.count,
  };
}

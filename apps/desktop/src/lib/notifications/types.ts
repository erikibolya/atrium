/**
 * Notification wire/view types.
 *
 * P5-07 owns the final server contract (`notifications.rs`, `/api/v1/notifications*`); P6-02
 * consumes a tolerant, injectable adapter with this shape and ignores unknown fields. Field names
 * keep wire snake_case. No notification payload may contain secrets; UI summaries are bounded.
 */

export const NOTIFICATION_KINDS = [
  "review_ready",
  "needs_attention",
  "agent_finished",
  "proof_ready",
  "comment_reply",
  "design_decision",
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
  project_id?: string | null;
  task_id?: string | null;
  run_id?: string | null;
  round_id?: string | null;
  created_at: string;
  read_at?: string | null;
}

export interface NeedsAttentionItem {
  task_id: string;
  project_id?: string | null;
  reason: string;
  summary?: string;
}

export interface NotificationsSnapshot {
  items: NotificationView[];
  /** Authoritative unread count from the server snapshot. */
  unread_count: number;
  needs_attention_items: NeedsAttentionItem[];
  needs_attention_count: number;
}

export interface NotificationsPageResponse {
  items?: unknown;
  next_cursor?: unknown;
  has_more?: unknown;
}

export interface NeedsAttentionResponse {
  items?: unknown;
  total?: unknown;
  counts?: unknown;
}

/** Injectable notifications adapter (P5-07 HTTP adapter or test fake). */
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
    project_id: optionalId(record.project_id),
    task_id: optionalId(record.task_id),
    run_id: optionalId(record.run_id),
    round_id: optionalId(record.round_id),
    created_at: createdAt,
    read_at: readAt,
  };
}

export function normalizeNeedsAttentionItem(raw: unknown): NeedsAttentionItem | null {
  if (!raw || typeof raw !== "object") return null;
  const record = raw as Record<string, unknown>;
  if (typeof record.task_id !== "string" || record.task_id.length === 0) return null;
  const reason =
    typeof record.reason === "string" && record.reason.length > 0
      ? record.reason.slice(0, 80)
      : "needs_attention";
  return {
    task_id: record.task_id,
    project_id: typeof record.project_id === "string" ? record.project_id : null,
    reason,
    summary: boundedText(record.summary, 200),
  };
}

/** Tolerant snapshot normalization for the provisional P5-07 response shapes. */
export function normalizeNotificationsSnapshot(
  notificationsBody: unknown,
  needsAttentionBody?: unknown,
): NotificationsSnapshot {
  const notificationRecord =
    notificationsBody && typeof notificationsBody === "object"
      ? (notificationsBody as Record<string, unknown>)
      : {};
  const rawItems = Array.isArray(notificationRecord.items)
    ? notificationRecord.items
    : Array.isArray(notificationsBody)
      ? notificationsBody
      : [];
  const seen = new Set<string>();
  const items: NotificationView[] = [];
  for (const raw of rawItems) {
    const item = normalizeNotification(raw);
    if (!item || seen.has(item.id)) continue;
    seen.add(item.id);
    items.push(item);
  }
  const derivedUnread = items.filter((item) => !item.read_at).length;
  const unreadCount =
    typeof notificationRecord.unread_count === "number" &&
    Number.isFinite(notificationRecord.unread_count)
      ? Math.max(0, Math.trunc(notificationRecord.unread_count))
      : derivedUnread;

  const attentionRecord =
    needsAttentionBody && typeof needsAttentionBody === "object"
      ? (needsAttentionBody as Record<string, unknown>)
      : {};
  const rawAttention = Array.isArray(attentionRecord.items) ? attentionRecord.items : [];
  const attentionItems: NeedsAttentionItem[] = [];
  const attentionSeen = new Set<string>();
  for (const raw of rawAttention) {
    const item = normalizeNeedsAttentionItem(raw);
    if (!item || attentionSeen.has(item.task_id)) continue;
    attentionSeen.add(item.task_id);
    attentionItems.push(item);
  }
  let attentionCount = attentionItems.length;
  if (typeof attentionRecord.total === "number" && Number.isFinite(attentionRecord.total)) {
    attentionCount = Math.max(0, Math.trunc(attentionRecord.total));
  } else if (
    typeof attentionRecord.needs_attention_count === "number" &&
    Number.isFinite(attentionRecord.needs_attention_count)
  ) {
    attentionCount = Math.max(0, Math.trunc(attentionRecord.needs_attention_count));
  } else if (attentionRecord.counts && typeof attentionRecord.counts === "object") {
    const entryCounts = Object.values(attentionRecord.counts as Record<string, unknown>);
    if (entryCounts.every((value) => typeof value === "number")) {
      attentionCount = Math.max(0, Math.trunc(entryCounts.reduce((sum, value) => sum + Number(value), 0)));
    }
  }
  return {
    items,
    unread_count: unreadCount,
    needs_attention_items: attentionItems,
    needs_attention_count: attentionCount,
  };
}

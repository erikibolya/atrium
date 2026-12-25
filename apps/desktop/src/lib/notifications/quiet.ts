/**
 * Notification privacy and quiet rules.
 *
 * OS notification content is strictly generic (kind -> bounded catalog copy); server titles,
 * summaries, comments, task text and secrets never leave the app for the OS notification center.
 * Opt-in is default off; mute/DND/quiet-hours suppress OS notifications; permission failure
 * falls back to the in-app center/toast; delivery is deduped by notification/event id so replay
 * and snapshot refetch never spam.
 */

import type { NotificationPreferences } from "../runtime/types";
import type { NotificationView, NotificationKind, NeedsAttentionItem } from "./types";
import { isUuid } from "../auth/validation";
import type { DeepLinkAction } from "../runtime/types";

export type PermissionState = "granted" | "denied" | "prompt" | "unavailable";

export const MAX_TITLE_CHARS = 120;
export const MAX_BODY_CHARS = 240;

function parseMinutes(raw: string): number | null {
  const match = /^(\d{2}):(\d{2})$/.exec(raw);
  if (!match) return null;
  const hour = Number(match[1]);
  const minute = Number(match[2]);
  if (hour < 0 || hour > 23 || minute < 0 || minute > 59) return null;
  return hour * 60 + minute;
}

/** True when the local time falls inside quiet hours (supports overnight windows). */
export function isInQuietHours(prefs: NotificationPreferences, now: Date): boolean {
  if (!prefs.quiet_hours_enabled) return false;
  const start = parseMinutes(prefs.quiet_hours_start);
  const end = parseMinutes(prefs.quiet_hours_end);
  if (start === null || end === null || start === end) return false;
  const minutes = now.getHours() * 60 + now.getMinutes();
  if (start < end) return minutes >= start && minutes < end;
  return minutes >= start || minutes < end;
}

export interface OsDecisionInput {
  preferences: NotificationPreferences;
  permission: PermissionState;
  now: Date;
  notificationId: string;
  seenIds: ReadonlySet<string>;
  eventId?: string;
}

export type OsDecisionReason =
  | "duplicate"
  | "opt_in_off"
  | "muted"
  | "do_not_disturb"
  | "quiet_hours"
  | "permission_denied"
  | "permission_prompt"
  | "permission_unavailable"
  | "allowed";

export interface OsDecision {
  show: boolean;
  reason: OsDecisionReason;
  /** Show an in-app fallback toast/center item when OS delivery is unavailable. */
  fallback: boolean;
}

export function decideOsNotification(input: OsDecisionInput): OsDecision {
  const { preferences, permission, now, notificationId, seenIds, eventId } = input;
  if (seenIds.has(notificationId) || (eventId && seenIds.has(`event:${eventId}`))) {
    return { show: false, reason: "duplicate", fallback: false };
  }
  if (!preferences.enabled) {
    return { show: false, reason: "opt_in_off", fallback: false };
  }
  if (preferences.muted) {
    return { show: false, reason: "muted", fallback: false };
  }
  if (preferences.do_not_disturb) {
    return { show: false, reason: "do_not_disturb", fallback: false };
  }
  if (isInQuietHours(preferences, now)) {
    return { show: false, reason: "quiet_hours", fallback: false };
  }
  if (permission === "denied") {
    return { show: false, reason: "permission_denied", fallback: true };
  }
  if (permission === "prompt") {
    return { show: false, reason: "permission_prompt", fallback: true };
  }
  if (permission === "unavailable") {
    return { show: false, reason: "permission_unavailable", fallback: true };
  }
  return { show: true, reason: "allowed", fallback: false };
}

/** Bounded generic OS copy for a notification kind (EN/CS catalogs; no server content). */
export function genericNotificationCopy(
  kind: NotificationKind,
  t: (key: string, params?: Record<string, string | number>) => string,
): { title: string; body: string } {
  const safeKind = [
    "review_ready",
    "needs_attention",
    "agent_finished",
    "proof_ready",
    "comment_reply",
    "design_decision",
    "design_decision_pending",
    "capture_created",
    "system",
  ].includes(kind)
    ? kind
    : "unknown";
  const title = t(`notifications.kind.${safeKind}.title`).slice(0, MAX_TITLE_CHARS);
  const body = t(`notifications.kind.${safeKind}.body`).slice(0, MAX_BODY_CHARS);
  return { title: title || "Atrium", body };
}

/** True when a string looks like a credential/secret marker and must never be shown/notified. */
export function containsSecretMarker(value: string): boolean {
  const lower = value.toLowerCase();
  return ["atr_pat_", "atr_agt_", "authorization", "set-cookie", "x-csrf-token", "bearer ", "password=", "token="].some(
    (marker) => lower.includes(marker),
  );
}

/** Builds a validated deep-link route for a notification (UUID references only; no secrets). */
export function routeForNotification(item: NotificationView): DeepLinkAction {
  const window =
    item.kind === "design_decision" ||
    item.kind === "design_decision_pending" ||
    item.kind === "proof_ready"
      ? "studio"
      : "hub";
  const action: DeepLinkAction = { window };
  if (isUuid(item.task_id)) action.task_id = item.task_id.toLowerCase();
  if (isUuid(item.run_id)) action.run_id = item.run_id.toLowerCase();
  if (isUuid(item.round_id)) action.round_id = item.round_id.toLowerCase();
  if (isUuid(item.project_id)) action.project_id = item.project_id.toLowerCase();
  const studyId = (item as { study_id?: string | null }).study_id;
  if (isUuid(studyId)) action.study_id = studyId.toLowerCase();
  return action;
}

/** Serializes a validated route into the documented `atrium://open?...` grammar. */
export function deepLinkForRoute(action: DeepLinkAction): string {
  const params = new URLSearchParams();
  params.set("window", action.window);
  for (const key of ["project_id", "study_id", "task_id", "run_id", "round_id"] as const) {
    const value = action[key];
    if (value && isUuid(value)) params.set(key, value.toLowerCase());
  }
  return `atrium://open?${params.toString()}`;
}

/** Tooltip/status summary for needs-attention counts (never invented; given server snapshot). */
export function badgeSummary(
  unreadCount: number,
  needsAttentionCount: number,
): { unread: number; needsAttention: number; tooltip: string } {
  const unread = Math.max(0, Math.min(9999, Math.trunc(unreadCount)));
  const needsAttention = Math.max(0, Math.min(9999, Math.trunc(needsAttentionCount)));
  let tooltip = "Atrium";
  if (unread > 0 && needsAttention > 0) {
    tooltip = `Atrium — ${unread} unread · ${needsAttention} needing attention`;
  } else if (unread > 0) {
    tooltip = `Atrium — ${unread} unread`;
  } else if (needsAttention > 0) {
    tooltip = `Atrium — ${needsAttention} needing attention`;
  }
  return { unread, needsAttention, tooltip };
}

export function needsAttentionCountFrom(
  items: readonly NeedsAttentionItem[],
  authoritativeCount?: number,
): number {
  if (typeof authoritativeCount === "number" && Number.isFinite(authoritativeCount)) {
    return Math.max(0, Math.trunc(authoritativeCount));
  }
  return items.length;
}

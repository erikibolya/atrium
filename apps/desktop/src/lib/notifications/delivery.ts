/**
 * Desktop notification delivery service: idempotent live event ingestion, bounded generic OS
 * notifications, quiet/permission rules, dedupe/replay suppression and in-app fallback.
 */

import type { EventEnvelope } from "../events/types";
import type { DeepLinkAction, NativeBridge, NotificationPreferences } from "../runtime/types";
import { normalizeNotification, type NotificationView } from "./types";
import { NotificationsStore, type LiveIngestResult } from "./store";
import {
  decideOsNotification,
  deepLinkForRoute,
  genericNotificationCopy,
  routeForNotification,
  type OsDecisionReason,
  type PermissionState,
} from "./quiet";

export interface NotificationDeliveryOptions {
  store: NotificationsStore;
  getPreferences: () => NotificationPreferences;
  native: Pick<
    NativeBridge,
    "notificationPermission" | "notificationShow" | "deepLinkOpen" | "windowOpen"
  >;
  translate: (key: string, params?: Record<string, string | number>) => string;
  onFallback?: (item: NotificationView, reason: OsDecisionReason) => void;
  now?: () => Date;
  permissionSource?: () => Promise<PermissionState>;
  maxSeen?: number;
}

export interface DeliveryOutcome {
  inserted: boolean;
  osShown: boolean;
  fallback: boolean;
  reason: string;
  item: NotificationView | null;
}

const NO_DELIVERY: DeliveryOutcome = {
  inserted: false,
  osShown: false,
  fallback: false,
  reason: "ignored",
  item: null,
};

export class NotificationDelivery {
  private readonly options: NotificationDeliveryOptions;
  private readonly seen = new Set<string>();
  private readonly maxSeen: number;
  private permission: PermissionState | null = null;
  private permissionInFlight: Promise<PermissionState> | null = null;

  constructor(options: NotificationDeliveryOptions) {
    this.options = options;
    this.maxSeen = options.maxSeen ?? 2048;
  }

  private now(): Date {
    return this.options.now ? this.options.now() : new Date();
  }

  /** Queries (and caches) the OS permission state. */
  async getPermission(force = false): Promise<PermissionState> {
    if (!force && this.permission !== null) return this.permission;
    if (this.permissionInFlight) return this.permissionInFlight;
    const source =
      this.options.permissionSource ??
      (() => this.options.native.notificationPermission().catch(() => "unavailable" as const));
    this.permissionInFlight = source()
      .then((state) => {
        this.permission = state;
        return state;
      })
      .catch(() => {
        this.permission = "unavailable";
        return "unavailable" as const;
      })
      .finally(() => {
        this.permissionInFlight = null;
      });
    return this.permissionInFlight;
  }

  /** Called when the authoritative snapshot loads: marks all existing ids seen (no replay spam). */
  markSnapshotLoaded(itemIds: Iterable<string>): void {
    for (const id of itemIds) this.remember(id);
  }

  /** Clears seen state on logout/profile switch/revocation. */
  reset(): void {
    this.seen.clear();
    this.permission = null;
  }

  private remember(key: string): void {
    this.seen.add(key);
    if (this.seen.size > this.maxSeen) {
      const first = this.seen.values().next().value;
      if (first !== undefined) this.seen.delete(first);
    }
  }

  private isSeen(itemId: string, eventId?: string): boolean {
    return this.seen.has(itemId) || (eventId ? this.seen.has(`event:${eventId}`) : false);
  }

  /**
   * Handles an account-stream event. Notification list/read state is always applied to the
   * store; OS notifications are only attempted for newly inserted live notifications.
   */
  async handleRealtimeEvent(event: EventEnvelope): Promise<DeliveryOutcome> {
    if (
      event.type !== "notification.created" &&
      event.type !== "notification.read" &&
      event.type !== "notification.read_all" &&
      event.type !== "notification.updated"
    ) {
      return NO_DELIVERY;
    }
    const ingest: LiveIngestResult = this.options.store.handleRealtimeEvent(event);
    if (event.type !== "notification.created") {
      return { ...NO_DELIVERY, inserted: false };
    }
    const item =
      ingest.item ??
      normalizeNotification(event.payload.notification ?? event.payload) ??
      null;
    if (!item) return NO_DELIVERY;
    if (!ingest.inserted) {
      return { inserted: false, osShown: false, fallback: false, reason: "duplicate", item };
    }
    if (this.isSeen(item.id, event.id)) {
      return { inserted: true, osShown: false, fallback: false, reason: "duplicate", item };
    }
    const permission = await this.getPermission();
    // Permission prompts and OS delivery may complete after a visibility change.
    const stillVisible = () => this.options.store.getState().items.includes(item);
    if (!stillVisible()) return NO_DELIVERY;
    const decision = decideOsNotification({
      preferences: this.options.getPreferences(),
      permission,
      now: this.now(),
      notificationId: item.id,
      seenIds: this.seen,
      eventId: event.id,
    });
    this.remember(item.id);
    this.remember(`event:${event.id}`);
    if (decision.reason === "duplicate") {
      return { inserted: true, osShown: false, fallback: false, reason: decision.reason, item };
    }
    if (decision.show) {
      const copy = genericNotificationCopy(item.kind, this.options.translate);
      try {
        await this.options.native.notificationShow(copy);
        return { inserted: true, osShown: true, fallback: false, reason: "allowed", item };
      } catch {
        if (!stillVisible()) return NO_DELIVERY;
        this.options.onFallback?.(item, "permission_unavailable");
        return {
          inserted: true,
          osShown: false,
          fallback: true,
          reason: "show_failed",
          item,
        };
      }
    }
    if (decision.fallback) {
      this.options.onFallback?.(item, decision.reason);
    }
    return {
      inserted: true,
      osShown: false,
      fallback: decision.fallback,
      reason: decision.reason,
      item,
    };
  }

  /** Opens a notification target via validated deep link/window routing (never auto-auth). */
  async openNotification(item: NotificationView): Promise<void> {
    const route = routeForNotificationSafe(item);
    const deepLink = deepLinkForRouteSafe(route);
    try {
      await this.options.native.deepLinkOpen(deepLink);
    } catch {
      try {
        await this.options.native.windowOpen(route.window);
      } catch {
        // Navigation is best effort; the notification stays readable in the center.
      }
    }
  }
}

function routeForNotificationSafe(item: NotificationView): DeepLinkAction {
  return routeForNotification(item);
}

function deepLinkForRouteSafe(action: DeepLinkAction): string {
  return deepLinkForRoute(action);
}

export { NotificationsStore };

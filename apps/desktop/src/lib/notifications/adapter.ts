/**
 * HTTP notifications adapter over the authenticated Atrium API client.
 *
 * P5-07 owns the final server notification/needs-attention contract; this adapter calls the
 * agreed provisional endpoints (`/api/v1/notifications`, `/read`, `/read-all`,
 * `/api/v1/needs-attention`) and tolerates unknown fields / additive response shapes. A 404 on
 * notifications returns an empty snapshot so the desktop shell still works against older servers;
 * P6-02 handoff records the endpoint contract to reconcile when P5-07 lands.
 */

import { AtriumApiError } from "../api/errors";
import type { AtriumApiClient } from "../api/client";
import type {
  NeedsAttentionItem,
  NotificationsAdapter,
  NotificationsSnapshot,
  NotificationView,
} from "./types";
import {
  EMPTY_NOTIFICATIONS_SNAPSHOT,
  normalizeNotificationsSnapshot,
} from "./types";

export function createHttpNotificationsAdapter(client: AtriumApiClient): NotificationsAdapter {
  return {
    async listNotifications(projectId?: string): Promise<NotificationsSnapshot> {
      try {
        const { snapshot } = await client.listNotificationsSnapshot(projectId);
        return snapshot;
      } catch (error) {
        if (error instanceof AtriumApiError && error.status === 404) {
          return { ...EMPTY_NOTIFICATIONS_SNAPSHOT };
        }
        throw error;
      }
    },
    async markRead(notificationId: string): Promise<NotificationView | null> {
      return client.markNotificationRead(notificationId);
    },
    async markAllRead(projectId?: string): Promise<void> {
      await client.markAllNotificationsRead(projectId);
    },
    async needsAttention(
      projectId?: string,
    ): Promise<{ items: NeedsAttentionItem[]; count: number }> {
      try {
        const result = await client.request<unknown>(
          "GET",
          `/api/v1/needs-attention${projectId ? `?project_id=${encodeURIComponent(projectId)}` : ""}`,
        );
        const normalized = normalizeNotificationsSnapshot({ items: [] }, result.data);
        return {
          items: normalized.needs_attention_items,
          count: normalized.needs_attention_count,
        };
      } catch (error) {
        if (error instanceof AtriumApiError && error.status === 404) {
          return { items: [], count: 0 };
        }
        throw error;
      }
    },
  };
}

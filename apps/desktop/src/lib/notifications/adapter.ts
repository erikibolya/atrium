/**
 * HTTP notifications adapter over the authenticated Atrium API client.
 *
 * Uses the real server endpoints (crates/atrium-server/src/visual/api.rs):
 * - `GET /api/v1/me/notifications` (cursor pagination)
 * - `GET /api/v1/me/notifications/unread-count`
 * - `POST /api/v1/me/notifications/{id}/read`
 * - `POST /api/v1/me/notifications/read-all`
 * - `GET /api/v1/projects/{project_id}/needs-attention`
 *
 * Errors surface to the store instead of being swallowed as empty snapshots so the notification
 * center can show its error/retry state.
 */

import type { AtriumApiClient } from "../api/client";
import type {
  NeedsAttentionItem,
  NotificationsAdapter,
  NotificationsSnapshot,
  NotificationView,
} from "./types";

export function createHttpNotificationsAdapter(client: AtriumApiClient): NotificationsAdapter {
  return {
    async listNotifications(projectId?: string): Promise<NotificationsSnapshot> {
      const { snapshot } = await client.listNotificationsSnapshot(projectId);
      return snapshot;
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
      if (!projectId) return { items: [], count: 0 };
      return client.getProjectNeedsAttention(projectId);
    },
  };
}

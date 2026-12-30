import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { observedTaskRevision, queryKeys, taskRemoved, visibleTaskRows } from "../../lib/events/reconcile";
import { requireResponseMatch } from "./errors";
import { checkTaskDeployments } from "./deployments";
import type { BoardCardView, CommentView, HubApi, TaskView } from "./types";

/** Validate before returning from a query so another task's data cannot enter
 * the cache, even when the response arrives after navigation. */
export function checkProjectTasks(rows: TaskView[], projectId: string, client: QueryClient, detailId?: string) {
  requireResponseMatch(Array.isArray(rows) && rows.every(row => row?.project_id === projectId &&
    typeof row.id === "string" && !!row.id.trim() && Number.isSafeInteger(row.revision) && row.revision > 0) &&
    new Set(rows.map(row => row.id)).size === rows.length);
  const visible = rows.filter(row => !taskRemoved(client, projectId, row.id));
  // The detail has its own authoritative query. Keep the project-wide list
  // independent of which task happened to open it.
  requireResponseMatch(visible.every(row => row.id === detailId ||
    row.revision >= observedTaskRevision(client, projectId, row.id)));
  return visible;
}

export function useProjectAttention(api: HubApi, projectId?: string | null, accessScope?: string) {
  const client = useQueryClient();
  const prefix = queryKeys.needsAttention(projectId ?? undefined);
  return useQuery({
    queryKey: accessScope ? [...prefix, accessScope] : prefix,
    ...(accessScope ? { gcTime: 0 } : {}),
    enabled: Boolean(projectId),
    queryFn: async ({ signal }) => {
      if (!projectId) return { items: [], count: 0 };
      const page = await api.getNeedsAttention(projectId);
      signal.throwIfAborted();
      const items = visibleTaskRows(client, projectId, page.items);
      return { items, count: Math.max(0, page.count - (page.items.length - items.length)) };
    },
    retry: false,
  });
}

export type CandidateTask = Pick<BoardCardView, "id" | "title" | "status" | "revision">;

/** Freezing a beta candidate requires a complete Done list. Never select
 * a hidden row from an old page, a different project or a failed refresh. */
export function useCandidateTasks(api: HubApi, projectId: string, enabled: boolean) {
  const client = useQueryClient();
  return useQuery({
    queryKey: queryKeys.candidateTasks(projectId),
    enabled,
    retry: false,
    queryFn: async ({ signal }) => {
      const tasks = new Map<string, CandidateTask>();
      const cursors = new Set<string>();
      let cursor: string | undefined;
      let total: number | undefined;
      for (;;) {
        const page = await api.getBoard(projectId, { tab: "done", limit: 100, ...(cursor ? { cursor } : {}) });
        signal.throwIfAborted();
        requireResponseMatch(page?.project_id === projectId && Array.isArray(page.items) && typeof page.has_more === "boolean");
        total ??= page.counts?.done;
        requireResponseMatch(Number.isSafeInteger(total) && total >= 0 && page.counts?.done === total);
        for (const card of page.items) {
          requireResponseMatch(card?.tab === "done" && typeof card.id === "string" && !!card.id.trim() &&
            !tasks.has(card.id) && Number.isSafeInteger(card.revision) && card.revision > 0 && typeof card.title === "string");
          const { id, title, status, revision } = card;
          tasks.set(id, { id, title, status, revision });
        }
        cursor = page.next_cursor;
        if (!page.has_more) {
          requireResponseMatch(!cursor && tasks.size === total);
          const visible = [...tasks.values()].filter(task =>
            task.status === "done" && !taskRemoved(client, projectId, task.id));
          requireResponseMatch(visible.every(task => task.revision >= observedTaskRevision(client, projectId, task.id)));
          return visible;
        }
        requireResponseMatch(typeof cursor === "string" && !!cursor.trim() && !cursors.has(cursor) &&
          page.items.length > 0 && tasks.size < total);
        cursors.add(cursor);
      }
    },
  });
}

export function checkComment(row: CommentView, project: string, task: string, id?: string) {
  requireResponseMatch(row?.project_id === project && row.target_kind === "task" && row.target_id === task &&
    Boolean(row.id) && (id === undefined || row.id === id));
  return row;
}

/** Both board badges and the detail panel use the same validated snapshot. */
export function useTaskDeployments(api: HubApi, projectId: string, taskId: string, enabled = true) {
  return useQuery({
    queryKey: queryKeys.taskDeployments(taskId),
    meta: { projectId },
    enabled,
    queryFn: async () => checkTaskDeployments(taskId, await api.getTaskDeployments(taskId), projectId),
    retry: false,
  });
}

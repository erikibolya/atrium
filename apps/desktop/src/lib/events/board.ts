import type { BoardCardView, BoardSnapshotView } from "../../modules/hub/types";

/** Adjust only counts for rows present in this response. The server owns
 * placement, hidden children, other pages and the next cursor. */
export function filterBoard(page: BoardSnapshotView, removed: (id: string) => boolean): BoardSnapshotView {
  const counts = { ...page.counts };
  const items: BoardCardView[] = [];
  for (const card of page.items ?? []) {
    if (removed(card.id)) {
      const count = counts[card.tab];
      if (count !== undefined) counts[card.tab] = Math.max(0, count - 1);
      continue;
    }
    if (!card.children?.length) {
      items.push(card);
      continue;
    }
    const updated = { ...card };
    updated.children = card.children.filter(child => {
      if (!removed(child.id)) return true;
      const closed = child.status === "done" || child.status === "cancelled";
      const active = child.status === "running" || child.status === "review";
      const field = closed ? "closed_child_count" : "open_child_count";
      updated.child_count = Math.max(0, updated.child_count - 1);
      updated[field] = Math.max(0, updated[field] - 1);
      if (active) updated.active_child_count = Math.max(0, updated.active_child_count - 1);
      if (child.needs_attention) updated.attention_child_count = Math.max(0, updated.attention_child_count - 1);
      return false;
    });
    items.push(updated.children.length === card.children.length ? card : updated);
  }
  const hidden = (page.items?.length ?? 0) - items.length;
  if (!hidden) return { ...page, items };
  counts.total = Math.max(0, counts.total - hidden);
  return { ...page, items, counts, total_count: Math.max(0, page.total_count - hidden) };
}

export function isBoardPage(data: Record<string, unknown>): data is Record<string, unknown> & BoardSnapshotView {
  return typeof data.project_id === "string" && Array.isArray(data.items) && !!data.counts;
}

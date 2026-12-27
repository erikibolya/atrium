import { replaceEqualDeep } from "@tanstack/react-query";

/** A partial event sets a lower bound. Never assign its revision to old settings. */
interface ProjectSnapshot {
  id: string;
  revision: number;
  pendingProjectRevision?: number;
}

export function projectSnapshotPending(project: unknown): boolean {
  return !!project && typeof project === "object" && "pendingProjectRevision" in project &&
    typeof project.pendingProjectRevision === "number";
}

function newest<T extends ProjectSnapshot>(previous: T | undefined, incoming: T): T {
  if (!previous) return incoming;
  const complete = previous.revision > incoming.revision ? previous : incoming;
  const pending = Math.max(previous.pendingProjectRevision ?? 0, incoming.pendingProjectRevision ?? 0);
  if (pending > complete.revision) return { ...complete, pendingProjectRevision: pending };
  return complete;
}

/** Active and archive pages can straddle a move. Keep the order of first appearance. */
export function mergeProjects<T extends ProjectSnapshot>(...pages: readonly T[][]): T[] {
  const rows = new Map<string, T>();
  for (const page of pages) {
    for (const row of page) rows.set(row.id, newest(rows.get(row.id), row));
  }
  return [...rows.values()];
}

/** The incoming list owns visibility. Only compare revisions for IDs still present. */
export function reconcileProjectList(previous: unknown, incoming: unknown): unknown {
  if (!Array.isArray(previous) || !Array.isArray(incoming)) return incoming;
  const seen = new Map<string, ProjectSnapshot>(previous.map(row => [row.id, row]));
  return replaceEqualDeep(previous, incoming.map(row => newest(seen.get(row.id), row)));
}

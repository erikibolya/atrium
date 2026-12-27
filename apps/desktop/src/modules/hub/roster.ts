import { requireResponseMatch } from "./errors";
import type { AgentRosterView, RoleView, TeamView } from "./types";

type DirectoryItem = AgentRosterView | RoleView | TeamView;

/** Used at the transport boundary and by views with an injected HubApi. */
export function checkDirectory<T extends DirectoryItem>(projectId: string, rows: T[]) {
  requireResponseMatch(Array.isArray(rows));
  const seen = new Set<string>();
  for (const row of rows) {
    requireResponseMatch(row?.project_id === projectId && typeof row.id === "string" && !!row.id.trim() &&
      !seen.has(row.id) && typeof row.name === "string" && !!row.name.trim() &&
      Number.isSafeInteger(row.revision) && row.revision > 0);
    seen.add(row.id);
  }
  return rows;
}

export function checkSaved<T extends DirectoryItem>(projectId: string, saved: T, previous?: T | null) {
  checkDirectory(projectId, [saved]);
  // The original role and agent endpoints can return baseline revision 1.
  if (previous) requireResponseMatch(saved.id === previous.id && saved.revision >= previous.revision);
}

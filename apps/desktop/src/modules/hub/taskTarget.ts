import type { TeamFilterState } from "./TeamFilter";
import type { RoleView, TeamView } from "./types";

export interface TaskTarget {
  mode: "selected" | "default" | "choose" | "implicit";
  team?: TeamView;
  choices?: TeamView[];
  blocked?: boolean;
}

export function taskTarget(filter: TeamFilterState | undefined, projectQueue: boolean): TaskTarget {
  if (!filter?.canList) return { mode: "implicit", blocked: !!filter?.blocked || !!filter?.teamId };
  const { teams, teamId, blocked, failed, pending, unsupported } = filter;
  const unavailable = blocked || pending || (failed && !unsupported);
  const active = teams.filter(team => !team.archived_at);
  if (!projectQueue && teamId) {
    const team = active.find(item => item.id === teamId);
    return { mode: "selected", team, blocked: unavailable || !team };
  }
  if (!teams.length) return { mode: "implicit", blocked: unavailable };
  const defaults = active.filter(team => team.is_default === true);
  if (defaults.length === 1) return { mode: "default", team: defaults[0], blocked: unavailable };
  return { mode: "choose", choices: active, blocked: unavailable || !active.length };
}

export function targetRoles(items: RoleView[], projectId: string, teamId?: string) {
  const roles = new Map<string, RoleView>();
  for (const role of items) {
    if (role.project_id !== projectId || role.status !== "active" || role.key === "orchestrator") continue;
    if (role.team_id != null && role.team_id !== teamId) continue;
    if (role.team_id || !roles.has(role.key)) roles.set(role.key, role);
  }
  return Array.from(roles.values());
}

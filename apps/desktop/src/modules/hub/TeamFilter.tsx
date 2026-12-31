import * as React from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { RefreshCw } from "lucide-react";
import { Button, Select } from "@atrium/ui";
import { queryKeys } from "../../lib/events/reconcile";
import { isActionDenied } from "./errors";
import { useHubI18n } from "./i18n";
import { principalHasScope, projectRoleFor } from "./permissions";
import { checkDirectory } from "./roster";
import { HubApiError } from "./types";
import type { HubApi, SessionView } from "./types";

// Keep directory reads independent of agent/role permissions. Roster refresh
// invalidates this prefix too, including after closing project settings.
export const TeamAccess = React.createContext("standalone");

export function useTeamDirectory(api: HubApi, projectId: string, scope: string, enabled = true) {
  const client = useQueryClient();
  const queryKey = React.useMemo(() => [...queryKeys.roster(projectId), "teams", scope] as const,
    [projectId, scope]);
  const directory = useQuery({
    queryKey,
    enabled,
    gcTime: 0,
    retry: false,
    queryFn: async ({ signal }) => {
      const teams = await api.listTeams(projectId);
      signal.throwIfAborted();
      return checkDirectory(projectId, teams);
    },
  });
  // React Query otherwise retains the last successful directory on a denied
  // refetch. Keep the error and observer so Retry still works.
  React.useLayoutEffect(() => {
    if (!directory.isError || !directory.data) return;
    const query = client.getQueryCache().find({ queryKey, exact: true });
    if (query?.state.status === "error") query.setState({ data: undefined, dataUpdatedAt: 0 });
  }, [client, directory.isError, directory.data, queryKey]);
  return directory;
}

export function useTeamFilter(
  api: HubApi, session: SessionView | null, projectId: string | undefined, observeTeams = true,
) {
  const instance = React.useId();
  const principal = session?.principal;
  const canList = !!projectId && session?.account.status === "active" &&
    principalHasScope(session, "project:read") &&
    (principal?.kind === "session" || !!principal?.project_ids.includes(projectId));
  // Only an opaque generation goes into query keys. A changed principal,
  // project or transport must reset selection before any child can fetch.
  const identity = JSON.stringify([projectId, session?.account.id, session?.account.status,
    session?.account.global_role, projectRoleFor(session, projectId), principal?.kind,
    principal?.token_id, principal?.read_only, principal?.scopes, principal?.project_ids]);
  const [state, setState] = React.useState({ api, identity, generation: 0, selected: "" });
  if (state.api !== api || state.identity !== identity) {
    setState({ api, identity, generation: state.generation + 1, selected: "" });
  }
  const scope = `${instance}:${state.generation}`;
  const directory = useTeamDirectory(api, projectId ?? "", scope, canList && observeTeams);
  const teams = canList && directory.isSuccess ? directory.data : [];
  const selected = state.selected;
  const teamId = teams.find(team => team.id === selected)?.id;
  const blocked = !!selected && !teamId;
  // A grant can disappear while viewing aggregate results as well. Invalidate
  // those snapshots when the accessible set shrinks, even with no selection.
  const [known, setKnown] = React.useState({ scope, ids: [] as string[], revision: 0 });
  if (known.scope !== scope || known.ids.length !== teams.length ||
      known.ids.some((id, index) => teams[index]?.id !== id)) {
    const ids = teams.map(team => team.id);
    const available = new Set(ids);
    const lost = known.scope === scope && known.ids.some(id => !available.has(id));
    setKnown({ scope, ids, revision: lost ? known.revision + 1 : known.revision });
  }
  const choose = (id: string) => {
    if (!id || teams.some(team => team.id === id)) setState({ ...state, selected: id });
  };
  return {
    scope, dataScope: `${scope}:${known.revision}`, canList, teams, teamId, blocked, choose,
    failed: directory.isError,
    manualRefresh: principal?.kind === "pat",
    unsupported: typeof api.listTeams !== "function" ||
      (directory.error instanceof HubApiError && [404, 405, 501].includes(directory.error.status)),
    refreshing: directory.isFetching,
    retry: directory.refetch,
    pending: directory.isPending,
  };
}

export type TeamFilterState = ReturnType<typeof useTeamFilter>;

// The status bar, tray and Board must observe the same attention query,
// including after a retry or the loss of a team grant. Standalone Hub
// instances own a separate scope.
export const WorkspaceTeamFilter = React.createContext<TeamFilterState | null>(null);

/** A selected team's read can be denied before a directory change arrives. */
export function useRecheckTeam(filter: TeamFilterState | undefined, error: unknown) {
  const retry = filter?.retry;
  const teamId = filter?.teamId;
  React.useEffect(() => {
    if (teamId && isActionDenied(error)) void retry?.({ cancelRefetch: false });
  }, [teamId, error, retry]);
}

export function TeamFilter({ filter }: { filter: TeamFilterState }) {
  const { t } = useHubI18n();
  const description = React.useId();
  const { teams, teamId, blocked, canList, failed, pending, choose, manualRefresh, refreshing } = filter;
  if (!canList || (!teams.length && !blocked && !failed && (!manualRefresh || pending))) return null;
  const warning = failed ? t("teamFilter.error") : blocked && !pending ? t("teamFilter.unavailable") : "";
  const reload = t("teamFilter.retry");
  return (
    <div className="flex min-w-0 max-w-full flex-wrap items-center gap-1.5 text-xs text-secondary">
      {/* PATs can miss team events. Roster refresh also waits for unrelated agent and run reads. */}
      {manualRefresh && (
        <Button type="button" size="xs" variant="ghost" className="size-7 px-0"
          aria-label={reload} title={reload} aria-busy={refreshing} aria-disabled={refreshing}
          onClick={() => { if (!refreshing) void filter.retry({ cancelRefetch: false }); }}>
          <RefreshCw aria-hidden="true" className={refreshing ? "motion-safe:animate-spin" : undefined} />
        </Button>
      )}
      <Select
        data-hub-team-filter="true"
        aria-label={t("teamFilter.label")}
        aria-describedby={warning ? description : undefined}
        wrapperClassName="min-w-0 max-w-full w-56"
        className="h-7 min-w-0 max-w-full truncate"
        value={blocked ? "unavailable" : teamId ?? ""}
        disabled={pending || (!blocked && failed)}
        onChange={event => choose(event.target.value)}
      >
        {blocked && <option disabled value="unavailable">{t("teamFilter.unavailable")}</option>}
        <option value="">{t("teamFilter.all")}</option>
        {teams.map(team => (
          <option key={team.id} value={team.id}>
            {team.name}{team.archived_at ? ` (${t("teams.archived")})` : ""}
          </option>
        ))}
      </Select>
      {warning && <span id={description} role="status" className="min-w-0 break-words">{warning}</span>}
      {failed && !manualRefresh && <Button type="button" size="xs" variant="secondary" onClick={() => void filter.retry()}>
        {reload}
      </Button>}
    </div>
  );
}

import { useMemo } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { queryKeys } from "../../lib/events/reconcile";
import { mergeProjects, reconcileProjectList } from "../../lib/events/projects";
import { HubApiError, type HubApi, type SessionView } from "./types";

// Keep credentials in the transport. Hub and the shell share the same access
// projection in a query client whose lifetime is scoped to the signed-in user.
function accessView({ account, principal, available_projects, server_time }: SessionView): SessionView {
  return {
    account,
    principal: {
      kind: principal.kind,
      ...(principal.token_id ? { token_id: principal.token_id } : {}),
      account_id: principal.account_id,
      global_role: principal.global_role,
      scopes: principal.scopes ?? [],
      project_ids: principal.project_ids ?? [],
      read_only: principal.read_only,
    },
    available_projects: available_projects ?? [],
    server_time,
  };
}

export function useHubSession(api: HubApi, initial?: SessionView | null) {
  const client = useQueryClient();
  return useQuery({
    queryKey: queryKeys.access,
    initialData: () => initial ? accessView(initial) : undefined,
    staleTime: Infinity,
    retry: false,
    queryFn: async () => {
      const owner = client.getQueryData<SessionView>(queryKeys.access)?.account.id ?? initial?.account.id;
      const next = await api.getSession();
      if (!next?.account?.id || next.account.status !== "active" || !next.principal ||
          (owner && owner !== next.account.id) ||
          (next.principal.account_id && next.principal.account_id !== next.account.id)) {
        throw new HubApiError(401, { code: "session_expired", message: "Session changed." });
      }
      return accessView(next);
    },
  });
}

/** Both queries share the projects prefix so realtime and mutation invalidations cover both. */
export function useHubProjects(api: HubApi, enabled = true) {
  const active = useQuery({
    queryKey: queryKeys.projects,
    enabled,
    queryFn: () => api.listProjects("active"),
    structuralSharing: reconcileProjectList,
  });
  const archive = useQuery({
    queryKey: queryKeys.archivedProjects,
    queryFn: () => api.listArchivedProjects?.() ?? [],
    structuralSharing: reconcileProjectList,
    enabled: enabled && !!api.listArchivedProjects,
    retry: false,
  });
  const data = useMemo(() => {
    if (!active.data || !archive.data?.length) return active.data;
    return mergeProjects(active.data, archive.data);
  }, [active.data, archive.data]);

  return {
    data,
    isPending: active.isPending || (!!api.listArchivedProjects && !archive.isFetched && !active.isError),
    isError: active.isError,
    error: active.error,
    refetch: active.refetch,
    // A retry after the first failure returns to pending. Keep the warning and board mounted.
    archiveError: archive.isError || (archive.isPending && archive.isFetched),
    retryArchive: archive.refetch,
    isFetchingArchive: archive.isFetching,
  };
}

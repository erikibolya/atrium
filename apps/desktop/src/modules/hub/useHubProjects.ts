import { useMemo } from "react";
import { useQuery } from "@tanstack/react-query";
import { queryKeys } from "../../lib/events/reconcile";
import type { HubApi } from "./types";

/** Both queries share the projects prefix so realtime and mutation invalidations cover both. */
export function useHubProjects(api: HubApi, enabled = true) {
  const active = useQuery({
    queryKey: queryKeys.projects,
    enabled,
    queryFn: () => api.listProjects("active"),
  });
  const archive = useQuery({
    queryKey: [...queryKeys.projects, "archived"],
    queryFn: () => api.listArchivedProjects?.() ?? [],
    enabled: enabled && !!api.listArchivedProjects,
    retry: false,
  });
  const data = useMemo(() => {
    if (!active.data || !archive.data?.length) return active.data;
    const ids = new Set(active.data.map(project => project.id));
    const projects = [...active.data];
    for (const project of archive.data) {
      if (ids.has(project.id)) continue;
      ids.add(project.id);
      projects.push(project);
    }
    return projects;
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

import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import { Camera, FileText, FolderGit2, Loader2, PenTool, RefreshCw } from "lucide-react";
import { Badge, Button, Panel, PanelBody, PanelHeader, cn } from "@atrium/ui";

import type { AtriumApiClient, ProjectView } from "../../lib/api/client";
import { queryKeys } from "../../lib/events/reconcile";
import { useI18n } from "../../lib/i18n";
import type { WindowLabel } from "../window";

export interface RuntimeHubProps {
  apiClient: AtriumApiClient;
  selectedProjectId: string | null;
  onSelectProject: (projectId: string) => void;
  onOpenWindow: (label: WindowLabel) => void;
}

export function RuntimeHub({
  apiClient,
  selectedProjectId,
  onSelectProject,
  onOpenWindow,
}: RuntimeHubProps) {
  const { t } = useI18n();
  const projects = useQuery({
    queryKey: queryKeys.projects,
    queryFn: async (): Promise<ProjectView[]> => {
      const result = await apiClient.listProjects();
      return Array.isArray(result.data?.items) ? result.data.items : [];
    },
  });

  const selected =
    projects.data?.find((project) => project.id === selectedProjectId) ?? null;

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden bg-canvas">
      <div className="flex items-center gap-2 border-b border-subtle bg-panel px-3 py-2">
        <FolderGit2 className="size-4 text-brand" aria-hidden="true" />
        <h1 className="text-xs font-semibold text-primary">{t("shell.hub.projects")}</h1>
        <Badge variant="outline">{projects.data?.length ?? 0}</Badge>
        <div className="ml-auto flex items-center gap-1">
          <Button variant="secondary" size="xs" onClick={() => onOpenWindow("studio")}>
            <PenTool className="size-3" aria-hidden="true" />
            {t("shell.hub.openDesign")}
          </Button>
          <Button variant="secondary" size="xs" onClick={() => onOpenWindow("capture")}>
            <Camera className="size-3" aria-hidden="true" />
            {t("shell.hub.openCapture")}
          </Button>
          <Button variant="secondary" size="xs" onClick={() => onOpenWindow("brief")}>
            <FileText className="size-3" aria-hidden="true" />
            {t("shell.hub.openBrief")}
          </Button>
        </div>
      </div>

      <div className="grid min-h-0 flex-1 gap-2 overflow-auto p-2 md:grid-cols-[minmax(220px,280px)_1fr]">
        <Panel className="min-h-0">
          <PanelHeader title={t("shell.hub.projects")} />
          <PanelBody className="p-1.5">
            {projects.isLoading ? (
              <p role="status" className="flex items-center gap-2 px-2 py-3 text-xs text-secondary">
                <Loader2 className="size-3.5 animate-spin text-brand" aria-hidden="true" />
                {t("shell.hub.loading")}
              </p>
            ) : projects.isError ? (
              <div role="alert" className="space-y-2 px-2 py-3 text-xs text-secondary">
                <p>{t("shell.hub.error")}</p>
                <Button variant="secondary" size="xs" onClick={() => void projects.refetch()}>
                  <RefreshCw className="size-3" aria-hidden="true" />
                  {t("shell.hub.retry")}
                </Button>
              </div>
            ) : (projects.data?.length ?? 0) === 0 ? (
              <div className="space-y-1 px-2 py-3 text-xs">
                <p className="font-medium text-secondary">{t("shell.hub.empty")}</p>
                <p className="text-[11px] leading-relaxed text-muted">{t("shell.hub.emptyHint")}</p>
              </div>
            ) : (
              <ul role="list" className="space-y-1">
                {projects.data!.map((project) => {
                  const active = project.id === selectedProjectId;
                  return (
                    <li key={project.id}>
                      <button
                        type="button"
                        aria-pressed={active}
                        onClick={() => onSelectProject(project.id)}
                        className={cn(
                          "flex w-full flex-col gap-0.5 rounded-sm border px-2 py-1.5 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                          active
                            ? "border-brand bg-selected text-primary"
                            : "border-transparent text-secondary hover:bg-hover hover:text-primary",
                        )}
                      >
                        <span className="truncate text-xs font-medium">{project.name}</span>
                        <span className="truncate font-mono text-[10px] text-muted">
                          {project.slug ?? project.id}
                        </span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </PanelBody>
        </Panel>

        <section
          aria-label={t("shell.hub.selected")}
          className="flex min-h-0 flex-col overflow-hidden rounded-md border border-subtle bg-panel"
        >
          <div className="border-b border-subtle bg-panel-raised px-3 py-2">
            <h2 className="text-xs font-semibold text-primary">
              {selected ? selected.name : t("shell.hub.placeholderTitle")}
            </h2>
            {selected ? (
              <p className="mt-0.5 font-mono text-[10px] text-muted">
                {selected.slug ?? selected.id}
                {selected.status ? ` · ${selected.status}` : ""}
              </p>
            ) : null}
          </div>
          <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 p-6 text-center">
            <FolderGit2 className="size-6 text-muted" aria-hidden="true" />
            <p className="text-xs font-medium text-secondary">{t("shell.hub.placeholderTitle")}</p>
            <p className="max-w-md text-[11px] leading-relaxed text-muted">
              {t("shell.hub.placeholderBody")}
            </p>
            <div className="mt-2 flex flex-wrap items-center justify-center gap-2">
              <Button variant="secondary" size="sm" onClick={() => onOpenWindow("studio")}>
                <PenTool className="size-3.5" aria-hidden="true" />
                {t("shell.hub.openDesign")}
              </Button>
              <Button variant="secondary" size="sm" onClick={() => onOpenWindow("capture")}>
                <Camera className="size-3.5" aria-hidden="true" />
                {t("shell.hub.openCapture")}
              </Button>
              <Button variant="secondary" size="sm" onClick={() => onOpenWindow("brief")}>
                <FileText className="size-3.5" aria-hidden="true" />
                {t("shell.hub.openBrief")}
              </Button>
            </div>
          </div>
        </section>
      </div>
    </div>
  );
}

import * as React from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Camera, FileText, FolderGit2, Loader2, PenTool, RefreshCw } from "lucide-react";
import { Badge, Button, Panel, PanelBody, PanelHeader, cn } from "@atrium/ui";

import type { AtriumApiClient } from "../../lib/api/client";
import { queryKeys } from "../../lib/events/reconcile";
import { useI18n, type Locale } from "../../lib/i18n";
import { HubModule, type HubApi, type HubModuleProps, type ProjectView } from "../../modules/hub";
import type { WindowLabel } from "../window";
import { ModuleErrorBoundary } from "./module-error-boundary";

export interface RuntimeHubProps {
  apiClient: AtriumApiClient;
  /** P6-03 Hub module API adapter over the P6-01 proxy transport. */
  hubApi: HubApi;
  selectedProjectId: string | null;
  onSelectProject: (projectId: string) => void;
  onOpenWindow: (label: WindowLabel) => void;
  /** Deep-link task reference forwarded to the Hub module. */
  initialTaskId?: string | null;
  locale?: Locale;
  onOpenModule?: HubModuleProps["onOpenModule"];
  /** Shared realtime connection slot shown inside the Hub header. */
  connectionSlot?: React.ReactNode;
}

export function RuntimeHub({
  apiClient,
  hubApi,
  selectedProjectId,
  onSelectProject,
  onOpenWindow,
  initialTaskId,
  locale = "en",
  onOpenModule,
  connectionSlot,
}: RuntimeHubProps) {
  const { t } = useI18n();
  const queryClient = useQueryClient();
  const projects = useQuery({
    queryKey: queryKeys.projects,
    queryFn: (): Promise<ProjectView[]> => hubApi.listProjects(),
  });
  void apiClient;

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-canvas">
      <div className="flex shrink-0 items-center gap-2 border-b border-subtle bg-panel px-3 py-2">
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

      <div className="grid min-h-0 flex-1 gap-2 overflow-hidden p-2 md:grid-cols-[minmax(220px,280px)_1fr]">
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
                        aria-label={project.name}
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
          className="flex min-h-0 min-w-0 flex-col overflow-hidden rounded-md border border-subtle bg-panel"
        >
          {projects.isLoading ? (
            <div className="flex flex-1 items-center justify-center p-6">
              <p role="status" className="flex items-center gap-2 text-xs text-secondary">
                <Loader2 className="size-3.5 animate-spin text-brand" aria-hidden="true" />
                {t("shell.hub.loading")}
              </p>
            </div>
          ) : (projects.data?.length ?? 0) === 0 ? (
            <div className="flex flex-1 flex-col items-center justify-center gap-2 p-6 text-center">
              <FolderGit2 className="size-6 text-muted" aria-hidden="true" />
              <p className="text-xs font-medium text-secondary">{t("shell.hub.empty")}</p>
              <p className="max-w-md text-[11px] leading-relaxed text-muted">
                {t("shell.hub.emptyHint")}
              </p>
              {projects.isError ? (
                <Button variant="secondary" size="xs" onClick={() => void projects.refetch()}>
                  <RefreshCw className="size-3" aria-hidden="true" />
                  {t("shell.hub.retry")}
                </Button>
              ) : null}
            </div>
          ) : (
            <ModuleErrorBoundary
              key={`hub:${selectedProjectId ?? "none"}:${initialTaskId ?? ""}`}
              title="Atrium Hub"
              titleLabel={t("shell.module.error.title")}
              body={t("shell.module.error.body")}
              retryLabel={t("shell.module.error.retry")}
            >
              <HubModule
                key={`hub-module:${locale}:${selectedProjectId ?? "none"}:${initialTaskId ?? ""}`}
                api={hubApi}
                locale={locale}
                queryClient={queryClient}
                selectedProjectId={selectedProjectId}
                onSelectProject={onSelectProject}
                initialProjectId={selectedProjectId ?? undefined}
                initialTaskId={initialTaskId ?? undefined}
                onOpenModule={onOpenModule}
                connectionSlot={connectionSlot}
                className="min-h-0 flex-1"
              />
            </ModuleErrorBoundary>
          )}
        </section>
      </div>
    </div>
  );
}

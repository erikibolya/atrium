import * as React from "react";
import { Check, ChevronDown, FolderGit2, Plus, Search, Settings } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  cn,
} from "@atrium/ui";
import { useI18n } from "../../lib/i18n";
import type { ProjectView } from "../../modules/hub";

/** Show the in-menu filter once the project list is long enough to need it. */
export const PROJECT_SEARCH_THRESHOLD = 6;

export interface ProjectSwitcherProps {
  projects: readonly ProjectView[];
  selectedProjectId: string | null;
  canManageProject: boolean;
  canCreateProject: boolean;
  onSelectProject: (projectId: string) => void;
  onOpenProjectSettings: () => void;
  onCreateProject: () => void;
}

/**
 * Single title-bar project switcher shared by Hub, Design, Capture and Brief. Search appears
 * for long lists; the active project, live/archived status and permission-gated footer actions
 * stay in one menu.
 */
export function ProjectSwitcher({
  projects,
  selectedProjectId,
  canManageProject,
  canCreateProject,
  onSelectProject,
  onOpenProjectSettings,
  onCreateProject,
}: ProjectSwitcherProps) {
  const { t } = useI18n();
  const [open, setOpen] = React.useState(false);
  const [query, setQuery] = React.useState("");
  const [showArchived, setShowArchived] = React.useState(false);

  React.useEffect(() => {
    if (!open) {
      setQuery("");
      setShowArchived(false);
    }
  }, [open]);

  // Filtering must not change the identity shown for a matching project.
  const nameCounts = React.useMemo(() => {
    const counts = new Map<string, number>();
    for (const project of projects) {
      const name = project.name.trim().toLowerCase();
      counts.set(name, (counts.get(name) ?? 0) + 1);
    }
    return counts;
  }, [projects]);
  const hasDuplicateName = (project: ProjectView) =>
    (nameCounts.get(project.name.trim().toLowerCase()) ?? 0) > 1;
  const labelFor = (project: ProjectView) =>
    hasDuplicateName(project) ? `${project.name} · ${project.slug}` : project.name;
  const selectedProject =
    projects.find((project) => project.id === selectedProjectId) ?? null;
  const projectLabel = selectedProject ? labelFor(selectedProject) : t("shell.project.none");
  const showSearch = projects.length >= PROJECT_SEARCH_THRESHOLD;
  const normalizedQuery = query.trim().toLowerCase();
  const archivedCount = projects.filter(project => project.status === "archived").length;
  const filteredProjects = normalizedQuery
    ? projects.filter(
        (project) =>
          project.name.toLowerCase().includes(normalizedQuery) ||
          (project.slug ?? "").toLowerCase().includes(normalizedQuery),
      )
    : projects.filter(project => showArchived || project.status !== "archived" || project.id === selectedProjectId);
  const showSettingsAction = Boolean(selectedProject) && canManageProject;
  const showFooter = showSettingsAction || canCreateProject;

  return (
    <DropdownMenu open={open} onOpenChange={setOpen}>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          data-slot="project-switcher-trigger"
          aria-label={t("shell.project.switch", { project: projectLabel })}
          title={projectLabel}
          className="inline-flex h-6 max-w-44 items-center gap-1 rounded-sm border border-subtle bg-panel px-1.5 text-xs text-secondary transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
        >
          <FolderGit2 className="size-3 shrink-0 text-muted" aria-hidden="true" />
          <span className="truncate">{selectedProject?.name ?? projectLabel}</span>
          {selectedProject?.status === "archived" && <span className="shrink-0">{t("shell.project.archived")}</span>}
          {selectedProject && hasDuplicateName(selectedProject) ? (
            <span className="truncate text-primary">· {selectedProject.slug}</span>
          ) : null}
          <ChevronDown className="size-3 shrink-0 text-muted" aria-hidden="true" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-64" data-project-switcher-menu="true">
        <DropdownMenuLabel>{t("shell.project.label")}</DropdownMenuLabel>
        {showSearch ? (
          <div className="relative px-1 pb-1" data-slot="project-switcher-search">
            <Search
              className="pointer-events-none absolute left-3 top-1/2 size-3 -translate-y-1/2 text-muted"
              aria-hidden="true"
            />
            <input
              type="search"
              role="searchbox"
              aria-label={t("shell.project.searchLabel")}
              placeholder={t("shell.project.searchPlaceholder")}
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onKeyDown={(event) => {
                // Keep typing in the filter from driving Radix's menu typeahead/selection.
                if (event.key !== "Escape") event.stopPropagation();
              }}
              className="h-7 w-full rounded-sm border border-subtle bg-panel pl-7 pr-2 text-xs text-primary outline-none placeholder:text-muted focus-visible:border-brand focus-visible:ring-2 focus-visible:ring-focus-ring"
            />
          </div>
        ) : null}
        <div className="max-h-64 overflow-y-auto" data-slot="project-switcher-list">
          <DropdownMenuRadioGroup
            value={selectedProjectId ?? ""}
            onValueChange={(next) => {
              setQuery("");
              onSelectProject(next);
            }}
          >
            {projects.length === 0 ? (
              <DropdownMenuItem disabled>{t("shell.project.none")}</DropdownMenuItem>
            ) : filteredProjects.length === 0 ? (
              <div role="status" className="px-2 py-2 text-xs text-muted">
                {t("shell.project.searchEmpty")}
              </div>
            ) : (
              filteredProjects.map((project) => {
                const active = project.id === selectedProjectId;
                const archived = project.status === "archived";
                return (
                  <DropdownMenuRadioItem
                    key={project.id}
                    value={project.id}
                    aria-label={labelFor(project)}
                    title={labelFor(project)}
                    data-project-id={project.id}
                    data-project-status={project.status}
                    data-active={active ? "true" : "false"}
                    className={cn("pr-2", active && "bg-selected")}
                  >
                    <span className="min-w-0 flex-1">
                      <span className="block truncate">{project.name}</span>
                      {hasDuplicateName(project) ? (
                        <span className="block break-all whitespace-normal text-xs text-secondary">
                          {project.slug}
                        </span>
                      ) : null}
                    </span>
                    {active ? (
                      <span
                        data-slot="project-active-marker"
                        className="inline-flex shrink-0 items-center gap-0.5 rounded-sm border border-brand bg-selected px-1 text-[10px] font-medium text-primary"
                      >
                        <Check className="size-2.5" aria-hidden="true" />
                        {t("shell.project.active")}
                      </span>
                    ) : null}
                    <span
                      data-slot="project-status"
                      data-status={archived ? "archived" : "live"}
                      className={cn(
                        "shrink-0 rounded-sm border px-1 text-[10px]",
                        archived
                          ? "border-warning-border bg-warning-bg text-warning"
                          : "border-success-border bg-success-bg text-success",
                      )}
                    >
                      {archived ? t("shell.project.archived") : t("shell.project.live")}
                    </span>
                  </DropdownMenuRadioItem>
                );
              })
            )}
          </DropdownMenuRadioGroup>
        </div>
        {archivedCount > 0 && !normalizedQuery && (
          <DropdownMenuItem aria-expanded={showArchived} onSelect={event => {
            event.preventDefault();
            setShowArchived(value => !value);
          }}>
            <ChevronDown aria-hidden="true" className={cn("size-3", showArchived && "rotate-180")} />
            {t("shell.project.archived")} · {archivedCount}
          </DropdownMenuItem>
        )}
        {showFooter ? (
          <>
            <DropdownMenuSeparator data-slot="project-actions-separator" />
            <div className="grid gap-0.5" data-slot="project-switcher-actions">
              {showSettingsAction ? (
                <DropdownMenuItem
                  data-action="project-settings"
                  onSelect={onOpenProjectSettings}
                >
                  <Settings aria-hidden="true" />
                  {t("shell.project.settings")}
                </DropdownMenuItem>
              ) : null}
              {canCreateProject ? (
                <DropdownMenuItem data-action="new-project" onSelect={onCreateProject}>
                  <Plus aria-hidden="true" />
                  {t("shell.project.new")}
                </DropdownMenuItem>
              ) : null}
            </div>
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

import * as React from "react";
import { ExternalLink, Plus, Sparkles } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Panel,
  PanelBody,
  PanelHeader,
  Textarea,
} from "@atrium/ui";

import { useSectionDrafts } from "./BriefEnvironmentDrafts";
import { buildSpecIndex, specCoverage } from "./spec";
import {
  linesFromText,
  mutateWorkspace,
  safeHttpUrl,
  textFromLines,
  type WorkspaceSectionProps,
} from "./workspace";

export function BriefEnvironmentOverview({
  workspace,
  t,
  disabled,
  onChange,
  onNavigateTab,
  onOpenApp,
}: WorkspaceSectionProps & {
  onNavigateTab?: (tab: string) => void;
  onOpenApp?: (appKey: string) => void;
}) {
  const [wizard, setWizard] = React.useState<"new" | "adopt" | null>(null);
  const { prompt, setPrompt, repoUrl, setRepoUrl } = useSectionDrafts();

  const overview = workspace.overview ?? {};
  const apps = Array.isArray(overview.apps) ? overview.apps : [];
  const techStack = Array.isArray(overview.tech_stack) ? overview.tech_stack : [];
  const constraints = Array.isArray(overview.constraints) ? overview.constraints : [];
  const sources = Array.isArray(overview.sources) ? overview.sources : [];
  const steps = workspace.steps ?? [];
  const diagrams = workspace.diagrams ?? [];
  const dataModels = workspace.data_models ?? [];
  const entityCount = dataModels.reduce(
    (total, model) => total + (model.entities?.length ?? 0),
    0,
  );
  const planTasks = workspace.plan?.tasks ?? [];
  const openQuestions = Array.isArray(overview.open_questions) ? overview.open_questions : [];
  const teamNotes = Array.isArray(overview.team_notes) ? overview.team_notes : [];
  const isV2 = (workspace.spec_nodes?.length ?? 0) > 0 || (workspace.screens?.length ?? 0) > 0;
  const specIndex = React.useMemo(() => buildSpecIndex(workspace), [workspace]);
  const coverage = React.useMemo(() => specCoverage(workspace, specIndex), [workspace, specIndex]);
  const coveragePercent =
    coverage.mockupEligible > 0
      ? Math.round((coverage.mockupCovered / coverage.mockupEligible) * 100)
      : 0;

  const updateOverview = (mutator: (draft: NonNullable<typeof workspace.overview>) => void) => {
    onChange(
      mutateWorkspace(workspace, (draft) => {
        draft.overview = draft.overview ?? {};
        mutator(draft.overview);
      }),
    );
  };

  const hasOverviewContent =
    (overview.summary ?? "").trim().length > 0 ||
    apps.length > 0 ||
    techStack.length > 0 ||
    constraints.length > 0 ||
    sources.length > 0;

  const counts: Array<{ key: string; label: string; value: number }> = isV2
    ? [
        { key: "functions", label: t("brief.env.overview.count.functions", { count: coverage.totalNodes }), value: coverage.totalNodes },
        { key: "screens", label: t("brief.env.overview.count.screens", { count: coverage.screens }), value: coverage.screens },
        { key: "actions", label: t("brief.env.overview.count.actions", { count: coverage.actionNodes }), value: coverage.actionNodes },
        { key: "rules", label: t("brief.env.overview.count.rules", { count: coverage.ruleNodes }), value: coverage.ruleNodes },
        { key: "states", label: t("brief.env.overview.count.states", { count: coverage.stateNodes }), value: coverage.stateNodes },
        { key: "edges", label: t("brief.env.overview.count.edges", { count: coverage.totalEdges }), value: coverage.totalEdges },
        { key: "cross_links", label: t("brief.env.overview.count.crossLinks", { count: coverage.crossAppEdges }), value: coverage.crossAppEdges },
        { key: "diagrams", label: t("brief.env.overview.count.diagrams", { count: diagrams.length }), value: diagrams.length },
        { key: "entities", label: t("brief.env.overview.count.entities", { count: entityCount }), value: entityCount },
        { key: "tasks", label: t("brief.env.overview.count.tasks", { count: planTasks.length }), value: planTasks.length },
        { key: "sources", label: t("brief.env.overview.count.sources", { count: sources.length }), value: sources.length },
      ]
    : [
        { key: "steps", label: t("brief.env.overview.count.steps", { count: steps.length }), value: steps.length },
        { key: "diagrams", label: t("brief.env.overview.count.diagrams", { count: diagrams.length }), value: diagrams.length },
        { key: "data_models", label: t("brief.env.overview.count.dataModels", { count: dataModels.length }), value: dataModels.length },
        { key: "entities", label: t("brief.env.overview.count.entities", { count: entityCount }), value: entityCount },
        { key: "tasks", label: t("brief.env.overview.count.tasks", { count: planTasks.length }), value: planTasks.length },
        { key: "sources", label: t("brief.env.overview.count.sources", { count: sources.length }), value: sources.length },
      ];

  return (
    <div className="space-y-3" data-brief-overview="true">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div>
          <h2 className="text-sm font-semibold text-primary">
            {t("brief.env.overview.title")}
          </h2>
          <p className="text-[11px] text-muted">{t("brief.env.overview.counts")}</p>
        </div>
        <div className="flex flex-wrap gap-1.5">
          <Button
            size="sm"
            variant="secondary"
            onClick={() => setWizard("new")}
            data-brief-wizard-open="new"
          >
            <Sparkles className="size-3.5" aria-hidden="true" />
            {t("brief.env.overview.newProject")}
          </Button>
          <Button
            size="sm"
            variant="secondary"
            onClick={() => setWizard("adopt")}
            data-brief-wizard-open="adopt"
          >
            <Plus className="size-3.5" aria-hidden="true" />
            {t("brief.env.overview.adoptProject")}
          </Button>
        </div>
      </div>

      <div className="flex flex-wrap gap-1.5" data-brief-overview-counts="true">
        {counts.map((count) => {
          const targetTab = isV2
            ? ({
                functions: "map",
                screens: "prototype",
                actions: "catalog",
                rules: "catalog",
                states: "catalog",
                edges: "map",
                cross_links: "map",
                diagrams: "diagrams",
                entities: "data_models",
                tasks: "plan",
                sources: "agents",
              } as Record<string, string>)[count.key]
            : ({
                steps: "steps",
                diagrams: "diagrams",
                data_models: "data_models",
                entities: "data_models",
                tasks: "plan",
                sources: "agents",
              } as Record<string, string>)[count.key];
          const badge = (
            <Badge
              key={count.key}
              variant="outline"
              data-brief-count={count.key}
              data-count-value={count.value}
            >
              {count.label}
            </Badge>
          );
          if (!onNavigateTab || !targetTab) return badge;
          return (
            <button
              key={count.key}
              type="button"
              data-brief-count-nav={count.key}
              data-brief-count-target={targetTab}
              aria-label={`${count.label} — ${targetTab}`}
              title={targetTab}
              onClick={() => onNavigateTab(targetTab)}
              className="rounded-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
            >
              <Badge
                variant="outline"
                data-brief-count={count.key}
                data-count-value={count.value}
                className="cursor-pointer hover:bg-hover"
              >
                {count.label}
              </Badge>
            </button>
          );
        })}
      </div>

      {isV2 ? (
        <div className="grid gap-3 xl:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]" data-brief-v2-summary="true">
          <Panel bordered data-brief-coverage="true">
            <PanelHeader
              title={t("brief.env.overview.coverage")}
              actions={<Badge variant={coveragePercent >= 90 ? "success" : "warning"}>{coveragePercent}%</Badge>}
            />
            <PanelBody className="space-y-2 p-3">
              <p className="text-xs text-secondary">
                {t("brief.env.overview.coverageValue", {
                  covered: coverage.mockupCovered,
                  total: coverage.mockupEligible,
                })}
              </p>
              <div className="h-2 overflow-hidden rounded-full border border-subtle bg-panel-raised" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={coveragePercent}>
                <div className="h-full bg-brand" style={{ width: `${coveragePercent}%` }} />
              </div>
              <div className="flex flex-wrap gap-1.5 text-[11px] text-secondary">
                {Object.entries(coverage.byKind)
                  .sort((left, right) => right[1] - left[1])
                  .slice(0, 8)
                  .map(([kind, value]) => (
                    <span key={kind} className="rounded-sm border border-subtle bg-panel-raised px-1.5 py-0.5">
                      {kind}: {value}
                    </span>
                  ))}
              </div>
              <p className="text-[11px] text-muted">
                {t("brief.env.overview.count.crossLinks", { count: coverage.crossAppEdges })} ·{" "}
                {t("brief.env.overview.count.sources", { count: sources.length })}
              </p>
            </PanelBody>
          </Panel>
          <div className="space-y-3">
            {teamNotes.length > 0 ? (
              <Panel bordered data-brief-team-notes="true">
                <PanelHeader title={t("brief.env.overview.teamNotes")} />
                <PanelBody className="p-3">
                  <ul role="list" className="space-y-1 text-[11px] leading-snug text-secondary">
                    {teamNotes.map((note, index) => (
                      <li key={`${note}-${index}`} className="flex gap-1.5">
                        <span aria-hidden="true" className="text-muted">•</span>
                        <span>{note}</span>
                      </li>
                    ))}
                  </ul>
                </PanelBody>
              </Panel>
            ) : null}
            {openQuestions.length > 0 ? (
              <Panel bordered data-brief-open-questions="true">
                <PanelHeader title={t("brief.env.overview.openQuestions")} actions={<Badge variant="outline">{openQuestions.length}</Badge>} />
                <PanelBody className="p-3">
                  <ul role="list" className="max-h-64 space-y-1 overflow-y-auto pr-1 text-[11px] leading-snug text-secondary">
                    {openQuestions.slice(0, 32).map((question, index) => (
                      <li key={`${question}-${index}`} className="flex gap-1.5">
                        <span aria-hidden="true" className="text-muted">•</span>
                        <span>{question}</span>
                      </li>
                    ))}
                  </ul>
                </PanelBody>
              </Panel>
            ) : null}
          </div>
        </div>
      ) : null}

      {!hasOverviewContent ? (
        <p
          role="note"
          className="rounded-sm border border-info-border bg-info-bg px-2.5 py-2 text-xs text-info"
          data-brief-overview-empty="true"
        >
          {t("brief.env.overview.empty")}
        </p>
      ) : null}

      <div className="grid gap-3 xl:grid-cols-2">
        <Panel bordered data-brief-overview-card="summary">
          <PanelHeader title={t("brief.env.overview.summary")} />
          <PanelBody className="space-y-2 p-3">
            <Textarea
              aria-label={t("brief.env.overview.summary")}
              rows={5}
              value={overview.summary ?? ""}
              placeholder={t("brief.env.overview.summaryPlaceholder")}
              disabled={disabled}
              onChange={(event) => {
                const value = event.target.value;
                updateOverview((draft) => {
                  draft.summary = value;
                });
              }}
            />
            {overview.summary && overview.summary.trim().length > 0 ? (
              <p className="whitespace-pre-wrap text-xs leading-relaxed text-secondary">
                {overview.summary}
              </p>
            ) : null}
          </PanelBody>
        </Panel>

        <Panel bordered data-brief-overview-card="tech">
          <PanelHeader
            title={t("brief.env.overview.techStack")}
            description={t("brief.env.overview.techStackHint")}
          />
          <PanelBody className="space-y-2 p-3">
            <Textarea
              aria-label={t("brief.env.overview.techStack")}
              rows={3}
              value={textFromLines(techStack)}
              disabled={disabled}
              onChange={(event) => {
                const next = linesFromText(event.target.value);
                updateOverview((draft) => {
                  draft.tech_stack = next;
                });
              }}
            />
            {techStack.length === 0 ? (
              <p className="text-[11px] text-muted">{t("brief.env.overview.emptyList")}</p>
            ) : (
              <ul role="list" className="flex flex-wrap gap-1.5" data-brief-tech-stack="true">
                {techStack.map((item, index) => (
                  <li key={`${item}-${index}`}>
                    <Badge variant="neutral">{item}</Badge>
                  </li>
                ))}
              </ul>
            )}
          </PanelBody>
        </Panel>

        <Panel bordered data-brief-overview-card="constraints">
          <PanelHeader
            title={t("brief.env.overview.constraints")}
            description={t("brief.env.overview.constraintsHint")}
          />
          <PanelBody className="space-y-2 p-3">
            <Textarea
              aria-label={t("brief.env.overview.constraints")}
              rows={3}
              value={textFromLines(constraints)}
              disabled={disabled}
              onChange={(event) => {
                const next = linesFromText(event.target.value);
                updateOverview((draft) => {
                  draft.constraints = next;
                });
              }}
            />
            {constraints.length === 0 ? (
              <p className="text-[11px] text-muted">{t("brief.env.overview.emptyList")}</p>
            ) : (
              <ul
                role="list"
                className="space-y-1 text-xs text-secondary"
                data-brief-constraints-list="true"
              >
                {constraints.map((item, index) => (
                  <li key={`${item}-${index}`} className="flex gap-1.5">
                    <span aria-hidden="true" className="text-muted">
                      •
                    </span>
                    <span>{item}</span>
                  </li>
                ))}
              </ul>
            )}
          </PanelBody>
        </Panel>

        <Panel bordered data-brief-overview-card="sources">
          <PanelHeader title={t("brief.env.overview.sources")} />
          <PanelBody className="space-y-2 p-3">
            {sources.length === 0 ? (
              <p className="text-[11px] text-muted">{t("brief.env.overview.sourcesEmpty")}</p>
            ) : (
              <ul role="list" className="space-y-1.5" data-brief-sources="true">
                {sources.map((source, index) => {
                  const href = safeHttpUrl(source.url);
                  return (
                    <li
                      key={`${source.kind}-${source.label}-${index}`}
                      data-brief-source={source.kind}
                      className="rounded-sm border border-subtle bg-panel-raised px-2 py-1.5"
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <Badge variant="outline">{source.kind}</Badge>
                        {href ? (
                          <a
                            href={href}
                            target="_blank"
                            rel="noreferrer noopener"
                            className="inline-flex items-center gap-1 text-xs font-medium text-link underline-offset-2 hover:underline"
                          >
                            {source.label}
                            <ExternalLink className="size-3" aria-hidden="true" />
                          </a>
                        ) : (
                          <span className="text-xs font-medium text-primary">
                            {source.label}
                          </span>
                        )}
                      </div>
                      {source.url && !href ? (
                        <p className="mt-0.5 break-all font-mono text-[10px] text-muted">
                          {source.url}
                        </p>
                      ) : null}
                      {source.note ? (
                        <p className="mt-0.5 text-[11px] leading-snug text-secondary">
                          {source.note}
                        </p>
                      ) : null}
                    </li>
                  );
                })}
              </ul>
            )}
          </PanelBody>
        </Panel>
      </div>

      <Panel bordered data-brief-overview-apps="true">
        <PanelHeader
          title={t("brief.env.overview.apps")}
          actions={<Badge variant="outline">{apps.length}</Badge>}
        />
        <PanelBody className="p-3">
          {apps.length === 0 ? (
            <p className="text-[11px] text-muted">{t("brief.env.overview.appsEmpty")}</p>
          ) : (
            <ul role="list" className="grid gap-2 md:grid-cols-2 xl:grid-cols-3">
              {apps.map((app) => (
                <li
                  key={app.key}
                  data-brief-app={app.key}
                  className="rounded-md border border-subtle bg-panel-raised p-2.5"
                >
                  <div className="flex items-start justify-between gap-2">
                    <h3 className="text-xs font-semibold text-primary">{app.name}</h3>
                    <div className="flex shrink-0 items-center gap-1">
                      {isV2 ? (
                        <Badge variant="outline" data-brief-app-count={app.key}>
                          {t("brief.env.overview.count.functions", {
                            count: coverage.byApp[app.key] ?? 0,
                          })}
                        </Badge>
                      ) : null}
                      <Badge variant="outline" className="font-mono">
                        {app.key}
                      </Badge>
                    </div>
                  </div>
                  {app.purpose ? (
                    <p className="mt-1 text-[11px] leading-snug text-secondary">
                      <span className="text-muted">{t("brief.env.overview.appPurpose")}: </span>
                      {app.purpose}
                    </p>
                  ) : null}
                  {app.tech ? (
                    <p className="mt-0.5 text-[11px] leading-snug text-secondary">
                      <span className="text-muted">{t("brief.env.overview.appTech")}: </span>
                      {app.tech}
                    </p>
                  ) : null}
                  {app.project_slug || app.project_id ? (
                    <p className="mt-1 text-[11px] leading-snug text-secondary">
                      <span className="text-muted">{t("brief.env.overview.appProject")}: </span>
                      <span className="font-mono">{app.project_slug ?? app.project_id}</span>
                      {app.brief_id ? (
                        <span className="ml-1 break-all font-mono text-[10px] text-muted">· {app.brief_id}</span>
                      ) : null}
                    </p>
                  ) : null}
                  {app.team ? (
                    <p className="mt-0.5 text-[11px] leading-snug text-secondary">
                      <span className="text-muted">{t("brief.env.overview.appTeam")}: </span>
                      {app.team}
                    </p>
                  ) : null}
                  {onOpenApp && isV2 && app.key && (coverage.byApp[app.key] ?? 0) > 0 ? (
                    <button
                      type="button"
                      data-brief-app-open={app.key}
                      onClick={() => onOpenApp(app.key)}
                      className="mt-1.5 inline-flex items-center gap-1 rounded-sm border border-subtle bg-panel px-1.5 py-0.5 text-[10px] font-medium text-link hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                    >
                      {t("brief.env.overview.openCatalog")}
                    </button>
                  ) : null}
                </li>
              ))}
            </ul>
          )}
        </PanelBody>
      </Panel>

      <Dialog
        open={wizard === "new"}
        onOpenChange={(open) => {
          if (!open) setWizard(null);
        }}
      >
        <DialogContent
          data-brief-wizard-dialog="new"
          closeLabel={t("brief.env.wizard.close")}
          showCloseButton={false}
        >
          <DialogHeader>
            <DialogTitle>{t("brief.env.wizard.newTitle")}</DialogTitle>
            <DialogDescription>{t("brief.env.wizard.newDescription")}</DialogDescription>
          </DialogHeader>
          <label className="block space-y-1 text-[11px] text-secondary">
            <span>{t("brief.env.wizard.prompt")}</span>
            <Textarea
              aria-label={t("brief.env.wizard.prompt")}
              rows={4}
              value={prompt}
              placeholder={t("brief.env.wizard.promptPlaceholder")}
              onChange={(event) => setPrompt(event.target.value)}
            />
          </label>
          <p
            role="note"
            data-brief-wizard-note="new"
            className="rounded-sm border border-info-border bg-info-bg px-2 py-1.5 text-[11px] leading-snug text-info"
          >
            {t("brief.env.wizard.nextSliceNote")}
          </p>
          <DialogFooter>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => setWizard(null)}
            >
              {t("brief.env.wizard.close")}
            </Button>
            <Button
              size="sm"
              disabled
              data-brief-wizard-next="new"
              title={t("brief.env.wizard.nextSliceNote")}
            >
              {t("brief.env.wizard.generateNext")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={wizard === "adopt"}
        onOpenChange={(open) => {
          if (!open) setWizard(null);
        }}
      >
        <DialogContent
          data-brief-wizard-dialog="adopt"
          closeLabel={t("brief.env.wizard.close")}
          showCloseButton={false}
        >
          <DialogHeader>
            <DialogTitle>{t("brief.env.wizard.adoptTitle")}</DialogTitle>
            <DialogDescription>{t("brief.env.wizard.adoptDescription")}</DialogDescription>
          </DialogHeader>
          <label className="block space-y-1 text-[11px] text-secondary">
            <span>{t("brief.env.wizard.repoUrl")}</span>
            <Input
              aria-label={t("brief.env.wizard.repoUrl")}
              value={repoUrl}
              placeholder={t("brief.env.wizard.repoPlaceholder")}
              onChange={(event) => setRepoUrl(event.target.value)}
            />
          </label>
          <p
            role="note"
            data-brief-wizard-note="adopt"
            className="rounded-sm border border-info-border bg-info-bg px-2 py-1.5 text-[11px] leading-snug text-info"
          >
            {t("brief.env.wizard.nextSliceNote")}
          </p>
          <DialogFooter>
            <Button variant="secondary" size="sm" onClick={() => setWizard(null)}>
              {t("brief.env.wizard.close")}
            </Button>
            <Button
              size="sm"
              disabled
              data-brief-wizard-next="adopt"
              title={t("brief.env.wizard.nextSliceNote")}
            >
              {t("brief.env.wizard.analyzeNext")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}

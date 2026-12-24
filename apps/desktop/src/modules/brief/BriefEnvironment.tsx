import * as React from "react";
import {
  ArrowLeft,
  Bot,
  ClipboardList,
  Database,
  LayoutDashboard,
  ListTree,
  Monitor,
  Network,
  Workflow,
} from "lucide-react";
import { Badge, Button, cn, type BadgeVariant } from "@atrium/ui";

import { BriefEnvironmentAgents } from "./BriefEnvironmentAgents";
import { BriefEnvironmentCatalog } from "./BriefEnvironmentCatalog";
import { BriefEnvironmentDataModel } from "./BriefEnvironmentDataModel";
import { BriefEnvironmentDiagrams } from "./BriefEnvironmentDiagrams";
import { BriefEnvironmentFlowMap } from "./BriefEnvironmentFlowMap";
import { BriefJourneys } from "./BriefJourneys";
import { ApprovedScreens } from "./JourneyDesign";
import { BriefEnvironmentOverview } from "./BriefEnvironmentOverview";
import { BriefEnvironmentPlan } from "./BriefEnvironmentPlan";
import { BriefEnvironmentPrototype } from "./BriefEnvironmentPrototype";
import { BriefEnvironmentPrototypeGallery } from "./BriefEnvironmentPrototypeGallery";
import { BriefEnvironmentSteps } from "./BriefEnvironmentSteps";
import type { BriefMessageKey } from "./catalog";
import type {
  BriefDocumentView,
  BriefStatus,
  BriefWorkspaceMode,
  BriefWorkspaceView,
} from "./types";
import type { WorkspaceTranslate } from "./workspace";
import { buildSpecIndex } from "./spec";

export { buildPrototypeSrcDoc, PROTOTYPE_CSP, workspaceHasContent } from "./workspace";

type WorkspaceTab =
  | "journeys"
  | "overview"
  | "map"
  | "catalog"
  | "steps"
  | "diagrams"
  | "data_models"
  | "prototype"
  | "plan"
  | "agents";

const STATUS_TONE: Record<BriefStatus, BadgeVariant> = {
  draft: "neutral",
  in_review: "info",
  approved: "success",
  changes_requested: "warning",
};

const MODE_LABEL_KEYS: Record<BriefWorkspaceMode, BriefMessageKey> = {
  new_project: "brief.env.mode.new_project",
  existing_project: "brief.env.mode.existing_project",
  mock: "brief.env.mode.mock",
};

const MODE_TONE: Record<BriefWorkspaceMode, BadgeVariant> = {
  new_project: "info",
  existing_project: "brand",
  mock: "warning",
};

type TabDefinition = {
  id: WorkspaceTab;
  labelKey: BriefMessageKey;
  icon: React.ComponentType<{ className?: string; "aria-hidden"?: boolean | "true" }>;
};

const STEPS_TAB: TabDefinition = { id: "steps", labelKey: "brief.env.nav.steps", icon: ListTree };
const LEGACY_TABS: TabDefinition[] = [
  { id: "overview", labelKey: "brief.env.nav.overview", icon: LayoutDashboard },
  STEPS_TAB,
  { id: "diagrams", labelKey: "brief.env.nav.diagrams", icon: Workflow },
  { id: "data_models", labelKey: "brief.env.nav.dataModels", icon: Database },
  { id: "prototype", labelKey: "brief.env.nav.prototype", icon: Monitor },
  { id: "plan", labelKey: "brief.env.nav.plan", icon: ClipboardList },
  { id: "agents", labelKey: "brief.env.nav.agents", icon: Bot },
];

const V2_TABS: TabDefinition[] = [
  { id: "overview", labelKey: "brief.env.nav.overview", icon: LayoutDashboard },
  { id: "journeys", labelKey: "brief.journey.title", icon: Network },
  { id: "map", labelKey: "brief.env.nav.map", icon: Workflow },
  { id: "catalog", labelKey: "brief.env.nav.catalog", icon: ListTree },
  { id: "diagrams", labelKey: "brief.env.nav.diagrams", icon: Workflow },
  { id: "data_models", labelKey: "brief.env.nav.dataModels", icon: Database },
  { id: "prototype", labelKey: "brief.env.nav.prototype", icon: Monitor },
  { id: "plan", labelKey: "brief.env.nav.plan", icon: ClipboardList },
  { id: "agents", labelKey: "brief.env.nav.agents", icon: Bot },
];

const MIXED_TABS = [...V2_TABS.slice(0, 1), STEPS_TAB, ...V2_TABS.slice(1)];

export interface BriefEnvironmentProps {
  api?: import("./types").BriefApi;
  brief: BriefDocumentView;
  workspace: BriefWorkspaceView;
  title: string;
  revision: number;
  status: BriefStatus;
  dirty: boolean;
  saving: boolean;
  locked: boolean;
  notice: string | null;
  conflict: boolean;
  error: string | null;
  t: WorkspaceTranslate;
  onWorkspaceChange: (next: BriefWorkspaceView) => void;
  onSave: () => void;
  onReloadLatest: () => void;
  onBack: () => void;
  onSwitchToClassic: () => void;
  initialNodeId?: string;
  initialScreen?: string;
  designAction?: (nodeId: string, screen: string) => React.ReactNode;
}

export function BriefEnvironment({
  api,
  brief,
  workspace,
  title,
  revision,
  status,
  dirty,
  saving,
  locked,
  notice,
  conflict,
  error,
  t,
  onWorkspaceChange,
  onSave,
  onReloadLatest,
  onBack,
  onSwitchToClassic,
  initialNodeId, initialScreen, designAction,
}: BriefEnvironmentProps) {
  const isV2 = (workspace.spec_nodes?.length ?? 0) > 0 || (workspace.screens?.length ?? 0) > 0;
  const hasJourneys = workspace.spec_nodes?.some(n => n.kind === "journey");
  const tabs = !isV2 ? LEGACY_TABS : workspace.steps?.length ? MIXED_TABS : V2_TABS;
  const [tab, frame] = initialScreen?.split(":") ?? [];
  const [activeTab, setActiveTab] = React.useState<WorkspaceTab>(() =>
    tabs.find(item => initialNodeId && item.id === tab)?.id ?? (hasJourneys ? "journeys" : "overview"));
  const mapActive = activeTab === "journeys" || activeTab === "map";
  const mapIndex = React.useMemo(
    () => mapActive ? buildSpecIndex(workspace) : undefined,
    [mapActive, workspace.spec_nodes, workspace.spec_edges, workspace.screens, workspace.overview?.sources],
  );
  const [originals, setOriginals] = React.useState<Map<string, string>>();
  const [selection, setSelection] = React.useState<{ id: string | null; frame?: number }>({
    id: initialNodeId ?? null,
    frame: tab === "journeys" && frame && /^\d+$/.test(frame) ? Number(frame) : undefined,
  });
  const selectNode = React.useCallback((id: string | null, frame?: number) => {
    setSelection({ id, frame });
  }, []);
  const [appFilterRequest, setAppFilterRequest] = React.useState<{
    appKey: string;
    nonce: number;
  } | null>(null);

  React.useEffect(() => {
    if (!tabs.some((tab) => tab.id === activeTab)) setActiveTab("overview");
  }, [tabs, activeTab]);

  React.useEffect(() => {
    if (activeTab !== "catalog") setAppFilterRequest(null);
  }, [activeTab]);

  const mode = workspace.mode;
  const modeLabel = mode ? t(MODE_LABEL_KEYS[mode] ?? "brief.env.mode.unknown") : t("brief.env.mode.unknown");
  const modeTone = mode ? MODE_TONE[mode] ?? "outline" : "outline";

  const renderSection = () => {
    const sectionProps = {
      workspace,
      t,
      disabled: locked || saving,
      onChange: onWorkspaceChange,
      designAction,
      selectedNodeId: selection.id,
      selectedFrame: selection.frame,
      onSelectNode: selectNode,
      appFilterRequest,
    };
    switch (activeTab) {
      case "overview":
        return (
          <BriefEnvironmentOverview
            {...sectionProps}
            onNavigateTab={(tab) => setActiveTab(tab as WorkspaceTab)}
            onOpenApp={(appKey) => {
              if (!isV2) return;
              setAppFilterRequest((previous) => ({
                appKey,
                nonce: (previous?.nonce ?? 0) + 1,
              }));
              setActiveTab("catalog");
            }}
          />
        );
      case "map":
        return <BriefEnvironmentFlowMap {...sectionProps} mapIndex={mapIndex} />;
      case "journeys":
        return <BriefJourneys {...sectionProps} api={api} mapIndex={mapIndex} projectId={brief.project_id} briefId={brief.id}
          originals={originals} setOriginals={setOriginals} />;
      case "catalog":
        return <BriefEnvironmentCatalog {...sectionProps} />;
      case "steps":
        return <BriefEnvironmentSteps {...sectionProps} />;
      case "diagrams":
        return <BriefEnvironmentDiagrams {...sectionProps} />;
      case "data_models":
        return <BriefEnvironmentDataModel {...sectionProps} />;
      case "prototype":
        return <><ApprovedScreens {...sectionProps} />{(workspace.screens?.length ?? 0) > 0 ? (
          <BriefEnvironmentPrototypeGallery {...sectionProps} />
        ) : workspace.prototype || !workspace.journey_designs?.some(d => d.approved) ? (
          <BriefEnvironmentPrototype {...sectionProps} />
        ) : null}</>;
      case "plan":
        return <BriefEnvironmentPlan {...sectionProps} />;
      case "agents":
        return <BriefEnvironmentAgents {...sectionProps} />;
    }
  };

  return (
    <div
      data-brief-workspace-view="environment"
      data-brief-id={brief.id}
      data-brief-status={status}
      data-brief-mode={mode ?? "unknown"}
      className="flex min-h-0 flex-1 flex-col overflow-hidden"
    >
      <div className="flex shrink-0 flex-wrap items-center gap-1.5 border-b border-subtle bg-toolbar px-2.5 py-1.5">
        <Button
          variant="ghost"
          size="xs"
          onClick={onBack}
          disabled={saving}
          data-brief-back-briefs="true"
        >
          <ArrowLeft className="size-3" aria-hidden="true" />
          {t("brief.contents")}
        </Button>
        {!hasJourneys && <Button
          variant="ghost"
          size="xs"
          onClick={() => setActiveTab("overview")}
          data-brief-back-overview="true"
        >
          {t("brief.env.backToOverview")}
        </Button>}
        <h2
          className="min-w-0 max-w-72 truncate text-xs font-semibold text-primary"
          data-brief-title="true"
        >
          {title}
        </h2>
        {workspace.app_scope ? (
          <Badge
            variant="outline"
            data-brief-app-scope={workspace.app_scope}
            title={t("brief.env.map.app")}
          >
            {(
              {
                admin: "Admin",
                business: "Business",
                public: "Public",
                cross: "Master",
                mock: "Demo",
              } as Record<string, string>
            )[workspace.app_scope] ?? workspace.app_scope}
          </Badge>
        ) : null}
        <Badge
          variant={modeTone}
          data-brief-mode-badge={mode ?? "unknown"}
          aria-label={t("brief.env.mode.aria")}
        >
          {modeLabel}
        </Badge>
        <Badge variant={STATUS_TONE[status]} data-brief-status-badge="true">
          {t(`brief.status.${status}` as BriefMessageKey)}
        </Badge>
        <span className="font-mono text-[11px] text-muted" data-brief-revision={revision}>
          {t("brief.workspace.revision", { revision })}
        </span>
        {dirty ? (
          <Badge variant="warning" data-dirty="true">
            {t("brief.editor.dirty")}
          </Badge>
        ) : null}
        <div className="ml-auto flex flex-wrap items-center gap-1.5">
          <Button
            size="sm"
            onClick={onSave}
            disabled={saving || locked || !dirty}
            data-brief-save="true"
          >
            {saving ? t("brief.editor.saving") : t("brief.editor.save")}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={onSwitchToClassic}
            data-brief-classic-toggle="true"
          >
            <Network className="size-3.5" aria-hidden="true" />
            {t("brief.env.classicToggle")}
          </Button>
        </div>
      </div>

      {locked ? (
        <p
          role="note"
          className="border-b border-warning-border bg-warning-bg px-2.5 py-1.5 text-[11px] text-warning"
        >
          {t("brief.editor.locked")}
        </p>
      ) : null}
      {notice ? (
        <p
          role="status"
          className="border-b border-success-border bg-success-bg px-2.5 py-1.5 text-[11px] text-success"
        >
          {notice}
        </p>
      ) : null}
      {conflict ? (
        <div
          role="alert"
          data-brief-conflict="true"
          className="flex flex-wrap items-center gap-2 border-b border-danger-border bg-danger-bg px-2.5 py-1.5 text-[11px] text-danger"
        >
          <span>{t("brief.editor.conflict")}</span>
          <Button variant="secondary" size="xs" onClick={onReloadLatest}>
            {t("brief.editor.reloadLatest")}
          </Button>
        </div>
      ) : null}
      {error ? (
        <p
          role="alert"
          className="border-b border-danger-border bg-danger-bg px-2.5 py-1.5 text-[11px] text-danger"
        >
          {error}
        </p>
      ) : null}

      <div className="flex min-h-0 flex-1 overflow-hidden">
        <nav
          aria-label={t("brief.env.nav.aria")}
          className="w-40 shrink-0 overflow-auto border-r border-subtle bg-panel p-2 lg:w-48"
        >
          <div role="tablist" aria-orientation="vertical" className="space-y-1">
            {tabs.map((tab, index) => {
              const Icon = tab.icon;
              const isActive = activeTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  role="tab"
                  id={`brief-env-tab-${tab.id}`}
                  aria-selected={isActive}
                  tabIndex={isActive ? 0 : -1}
                  onKeyDown={event => {
                    if (event.altKey || event.ctrlKey || event.metaKey) return;
                    const target = {
                      ArrowDown: (index + 1) % tabs.length,
                      ArrowUp: (index + tabs.length - 1) % tabs.length,
                      Home: 0,
                      End: tabs.length - 1,
                    }[event.key];
                    if (target === undefined) return;
                    event.preventDefault();
                    setActiveTab(tabs[target]!.id);
                    event.currentTarget.parentElement?.querySelectorAll<HTMLButtonElement>('[role="tab"]')[target]?.focus();
                  }}
                  aria-controls="brief-env-panel"
                  data-brief-nav={tab.id}
                  onClick={() => setActiveTab(tab.id)}
                  className={cn(
                    "flex w-full items-center gap-2 rounded-md border px-2 py-2 text-left text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                    isActive
                      ? "border-brand bg-selected text-primary"
                      : "border-transparent text-secondary hover:bg-hover hover:text-primary",
                  )}
                >
                  <Icon className="size-3.5 shrink-0" aria-hidden="true" />
                  <span className="min-w-0 break-words">{t(tab.labelKey)}</span>
                </button>
              );
            })}
          </div>
        </nav>

        <div
          role="tabpanel"
          id="brief-env-panel"
          aria-labelledby={`brief-env-tab-${activeTab}`}
          data-brief-panel={activeTab}
          className="min-h-0 min-w-0 flex-1 overflow-auto bg-canvas p-3"
        >
          {renderSection()}
        </div>
      </div>
    </div>
  );
}

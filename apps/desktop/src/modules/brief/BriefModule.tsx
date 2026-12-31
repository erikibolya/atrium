import * as React from "react";
import {
  ArrowLeft,
  BookOpen,
  CheckCircle2,
  CircleAlert,
  FileText,
  Loader2,
  Network,
  ShieldCheck,
  WifiOff,
} from "lucide-react";
import {
  Badge,
  Button,
  ConfirmDialog,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Panel,
  PanelBody,
  PanelFooter,
  PanelHeader,
  Select,
  Textarea,
  cn,
  type BadgeVariant,
} from "@atrium/ui";

import { normalizeBriefSelectionState } from "../../lib/deep-links";
import { WorkspaceEmpty, WorkspaceHeader } from "../WorkspaceHeader";
import { BriefStudyAction } from "./BriefStudyAction";
import { translateBrief, type BriefMessageKey } from "./catalog";
import { BriefApiError } from "./api";
import { VisualPreview } from "./links/VisualPreview";
import { BriefEnvironment } from "./BriefEnvironment";
import { EnvironmentDrafts, useEnvironmentDrafts } from "./BriefEnvironmentDrafts";
import { fetchContents, legacyItem, startDocument, type DocumentItem } from "./contents";
import { parseJourney } from "./journeyImport";
import { cloneWorkspace, workspaceHasContent } from "./workspace";
import type {
  BriefApi,
  BriefAuthStatus,
  BriefConnectionStatus,
  BriefDesignStudyHandler,
  BriefDesignStudyState,
  BriefNavigationTarget,
  BriefDocumentView,
  BriefEdgeKind,
  BriefLinkKindView,
  BriefLinkView,
  BriefLocale,
  BriefNodeKind,
  BriefNodeView,
  BriefProjectContext,
  BriefReviewView,
  BriefRevisionView,
  BriefSketchView,
  BriefStatus,
  BriefContentView,
  BriefWorkspaceView,
  ConversionCommitResponse,
  ConversionDraftView,
  SketchShapeKind,
  SketchShapeView,
} from "./types";

export interface BriefModuleProps {
  /** TaskWrite, separate from document management. The server checks every decision. */
  canReviewBrief?: boolean;
  discardRecoveryRef?: React.MutableRefObject<(() => void) | null>;
  accountId?: string;
  canManageDocuments?: boolean;
  onDirtyChange?: (dirty: boolean) => void;
  /** Auth phase from the desktop shell; defaults to signed out so the gate is fail-closed. */
  authStatus?: BriefAuthStatus;
  /** Realtime connection state from the shell. */
  connection?: BriefConnectionStatus;
  /** Project context indicator when the shell has a selected project available. */
  project?: BriefProjectContext | null;
  locale?: BriefLocale;
  version?: string;
  /** Optional shell slot rendered beside the header badges (e.g. shared status pill). */
  connectionSlot?: React.ReactNode;
  onBackToHub?: () => void;
  /**
   * Injectable Brief API (real transport or test fake). When omitted the P6-06 compatibility
   * placeholder is rendered so existing shell mounts stay fail-closed until wired.
   */
  api?: BriefApi;
  /** Opens a converted task in the Hub window (shell handoff). */
  onOpenTask?: (taskId: string) => void;
  /** Deep-link/route target restoring an exact Brief revision step or showing safe fallback. */
  showContents?: boolean;
  initialBriefId?: string;
  initialRevision?: number;
  initialNodeId?: string;
  initialScreen?: string;
  initialStudyId?: string;
  initialVariantId?: string;
  /** Persisted original Brief selection restored on return from a Design study. */
  initialSelection?: BriefDesignStudyState;
  /** Clears a consumed deep-link target in the shell. */
  onClearTarget?: () => void;
  /** Creates a linked Design study from the selected Brief step. */
  onCreateDesignStudy?: BriefDesignStudyHandler;
  /** Navigate only if the step that initiated the request is still open. */
  openStudyOnCreate?: boolean;
  /** Opens a created/linked Design study (shell navigation). */
  onOpenDesignStudy?: (target: BriefNavigationTarget) => void;
  className?: string;
}

const CONNECTION_KEYS: Record<BriefConnectionStatus, BriefMessageKey> = {
  online: "brief.connection.online",
  offline: "brief.connection.offline",
  reconnecting: "brief.connection.reconnecting",
  unknown: "brief.connection.unknown",
};

const CONNECTION_TONE: Record<BriefConnectionStatus, BadgeVariant> = {
  online: "success",
  offline: "danger",
  reconnecting: "warning",
  unknown: "neutral",
};

const CONNECTION_DOT: Record<BriefConnectionStatus, string> = {
  online: "bg-success",
  offline: "bg-danger",
  reconnecting: "bg-warning",
  unknown: "bg-muted",
};

const NODE_KINDS: BriefNodeKind[] = [
  "flowchart",
  "dependency",
  "machine_graph",
  "task",
  "goal",
  "note",
  "decision",
  "sketch",
];
const EDGE_KINDS: BriefEdgeKind[] = ["flow", "dependency", "transition"];
const SHAPE_KINDS: SketchShapeKind[] = ["rectangle", "ellipse", "line", "arrow", "text"];
const TASK_KINDS = ["implementation", "audit", "visual_task"] as const;

const STATUS_TONE: Record<BriefStatus, BadgeVariant> = {
  draft: "neutral",
  in_review: "info",
  approved: "success",
  changes_requested: "warning",
};

function errorMessage(error: unknown, t: (key: BriefMessageKey) => string): string {
  if (error instanceof BriefApiError) return error.message || t("brief.editor.error");
  if (error instanceof Error) return error.message || t("brief.editor.error");
  return t("brief.editor.error");
}

function uniqueId(prefix: string, existing: Iterable<string>): string {
  const taken = new Set(existing);
  for (let index = 1; index < 10_000; index += 1) {
    const candidate = `${prefix}-${index}`;
    if (!taken.has(candidate)) return candidate;
  }
  return `${prefix}-${Date.now()}`;
}

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(1, Math.max(0, value));
}

function cloneContent(content: BriefContentView): BriefContentView {
  return {
    title: content.title,
    description: content.description,
    graph: {
      nodes: content.graph.nodes.map((node) => ({
        ...node,
        acceptance_criteria: [...node.acceptance_criteria],
        dependencies: [...node.dependencies],
      })),
      edges: content.graph.edges.map((edge) => ({ ...edge })),
    },
    sketches: content.sketches.map((sketch) => ({
      ...sketch,
      shapes: sketch.shapes.map((shape) => ({ ...shape })),
    })),
    ...(content.workspace !== undefined
      ? { workspace: cloneWorkspace(content.workspace) }
      : {}),
  };
}

function splitLines(value: string): string[] {
  return value
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
}

function splitIds(value: string): string[] {
  return value
    .split(",")
    .map((id) => id.trim())
    .filter((id) => id.length > 0);
}

type ShapeGeometryField = "x" | "y" | "width" | "height" | "to_x" | "to_y";

function formatUnit(value: number): string {
  return String(Number(clamp01(value).toFixed(4)));
}

function ShapeNumberInput({
  ariaLabel,
  field,
  shapeId,
  value,
  disabled,
  onChange,
}: {
  ariaLabel: string;
  field: ShapeGeometryField;
  shapeId: string;
  value: number;
  disabled?: boolean;
  onChange: (value: number) => void;
}) {
  const [draft, setDraft] = React.useState(() => formatUnit(value));
  const [focused, setFocused] = React.useState(false);

  React.useEffect(() => {
    if (!focused) setDraft(formatUnit(value));
  }, [value, focused]);

  return (
    <Input
      type="number"
      min={0}
      max={1}
      step={0.01}
      aria-label={ariaLabel}
      data-shape-field={field}
      data-shape-for={shapeId}
      value={draft}
      disabled={disabled}
      className="h-6 w-14 px-1 font-mono text-[10px]"
      onFocus={() => setFocused(true)}
      onBlur={() => {
        setFocused(false);
        setDraft(formatUnit(value));
      }}
      onChange={(event) => {
        const raw = event.target.value;
        setDraft(raw);
        if (raw.trim() === "") return;
        const parsed = Number(raw);
        if (!Number.isFinite(parsed)) return;
        onChange(clamp01(parsed));
      }}
    />
  );
}

function MarkdownPreview({ text }: { text: string }) {
  const lines = text.split("\n");
  return (
    <div data-brief-markdown="true" className="space-y-1 text-xs leading-relaxed text-primary">
      {lines.map((line, index) => {
        const trimmed = line.trim();
        if (trimmed.startsWith("# ")) {
          return (
            <h3 key={index} className="text-sm font-semibold text-primary">
              {trimmed.slice(2)}
            </h3>
          );
        }
        if (trimmed.startsWith("## ")) {
          return (
            <h4 key={index} className="text-xs font-semibold text-primary">
              {trimmed.slice(3)}
            </h4>
          );
        }
        if (trimmed.startsWith("- ") || trimmed.startsWith("* ")) {
          return (
            <div key={index} className="flex gap-1.5 pl-1">
              <span aria-hidden="true" className="text-muted">
                •
              </span>
              <span>{trimmed.slice(2)}</span>
            </div>
          );
        }
        if (trimmed.length === 0) {
          return <div key={index} className="h-1" aria-hidden="true" />;
        }
        return <p key={index}>{line}</p>;
      })}
    </div>
  );
}

export function BriefModule({
  authStatus = "signed_out",
  connection = "unknown",
  canReviewBrief = true,
  project = null,
  locale = "en",
  version = "0.1.0",
  accountId,
  canManageDocuments,
  discardRecoveryRef,
  connectionSlot,
  onDirtyChange,
  onBackToHub,
  api,
  onOpenTask,
  className,
  ...navigation
}: BriefModuleProps) {
  const [guide, setGuide] = React.useState(false);
  const t = React.useCallback(
    (key: BriefMessageKey, params?: Record<string, string | number>) => translateBrief(locale, key, params),
    [locale],
  );
  React.useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.lang = locale === "cs" ? "cs" : "en";
    }
  }, [locale]);
  const authenticated = authStatus === "authenticated";
  const offline = authStatus === "offline" || (authenticated && connection === "offline");
  const connectionLabel = t(CONNECTION_KEYS[connection] ?? "brief.connection.unknown");
  const connectionTone = CONNECTION_TONE[connection] ?? "neutral";

  return (
    <div
      data-brief-module="brief"
      data-brief-project-id={project?.id}
      data-brief-locale={locale}
      data-brief-auth={authStatus}
      data-brief-workspace={api && authenticated ? "live" : "shell"}
      className={cn(
        "flex h-full min-h-0 min-w-0 flex-1 flex-col bg-window text-primary",
        className,
      )}
    >
      <WorkspaceHeader
        workspace="brief"
        icon={FileText}
        heading={t("brief.title")}
        description={t("brief.subtitle")}
        actions={<>
          {connectionSlot}
          {connectionSlot === undefined && <span
            role="status"
            aria-label={t("brief.connection.aria")}
            data-connection-state={connection}
            className="inline-flex h-6 items-center gap-1 rounded-full border border-default bg-panel-raised px-2 text-[11px] text-secondary"
          >
            <span
              aria-hidden="true"
              className={cn("size-1.5 rounded-full", CONNECTION_DOT[connection] ?? "bg-muted")}
            />
            {connectionLabel}
          </span>}
          {api && authenticated ? (
            <Button size="sm" variant="secondary" onClick={() => setGuide(true)}>
              <BookOpen className="size-4" aria-hidden="true" />{t("brief.guide")}
            </Button>
          ) : <Badge variant="outline">{t("brief.phaseBadge")}</Badge>}
        </>}
      />
      <Dialog open={guide} onOpenChange={setGuide}>
        <DialogContent className="max-h-[85vh] overflow-auto">
          <DialogHeader>
            <DialogTitle>{t("brief.guide")}</DialogTitle>
            <DialogDescription>{t("brief.guide.intro")}</DialogDescription>
          </DialogHeader>
          <ol className="list-decimal space-y-3 pl-5 text-sm leading-6 text-primary">
            {(["brief.guide.explore", "brief.guide.inspect", "brief.guide.sources", "brief.guide.save"] as const)
              .map(key => <li key={key}>{t(key)}</li>)}
          </ol>
          <p className="text-sm text-secondary">{t("brief.languages")}</p>
        </DialogContent>
      </Dialog>

      <main
        aria-label={t("brief.region")}
        className={cn(
          "min-h-0 flex-1 overflow-auto bg-canvas",
          api && authenticated ? "flex" : "flex items-center justify-center p-4",
        )}
      >
        {authStatus === "loading" ? (
          <Panel bordered className="w-full max-w-xl" data-brief-state="loading">
            <PanelBody className="flex items-center justify-center gap-2 p-6 text-xs text-secondary">
              <Loader2 className="size-3.5 animate-spin text-brand" aria-hidden="true" />
              <span role="status">{t("brief.title")}</span>
            </PanelBody>
          </Panel>
        ) : !authenticated ? (
          <Panel
            bordered
            className={cn(
              "w-full max-w-md border-danger-border",
              offline && "border-warning-border",
            )}
            data-brief-state={offline ? "offline" : "signed_out"}
          >
            <PanelBody className="space-y-3 p-4">
              <div className="flex items-start gap-2.5">
                <span
                  className={cn(
                    "inline-flex size-8 shrink-0 items-center justify-center rounded-md border",
                    offline
                      ? "border-warning-border bg-warning-bg text-warning"
                      : "border-danger-border bg-danger-bg text-danger",
                  )}
                >
                  {offline ? (
                    <WifiOff className="size-4" aria-hidden="true" />
                  ) : (
                    <ShieldCheck className="size-4" aria-hidden="true" />
                  )}
                </span>
                <div className="min-w-0">
                  <h2 role="alert" className="text-sm font-semibold text-primary">
                    {offline ? t("brief.offline.title") : t("brief.auth.title")}
                  </h2>
                  <p className="mt-1 text-xs leading-relaxed text-secondary">
                    {offline ? t("brief.offline.body") : t("brief.auth.body")}
                  </p>
                </div>
              </div>
              <p className="rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-[11px] text-muted">
                {t("brief.noDataNote")}
              </p>
              <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 border-t border-subtle pt-2 text-[11px]">
                <dt className="text-muted">{t("brief.gate.connectionLabel")}</dt>
                <dd className="text-right text-secondary">{connectionLabel}</dd>
                <dt className="text-muted">{t("brief.gate.version")}</dt>
                <dd className="text-right font-mono text-secondary">{version}</dd>
              </dl>
            </PanelBody>
          </Panel>
        ) : !api ? (
          <Panel
            bordered
            className="w-full max-w-xl overflow-hidden"
            data-brief-state="placeholder"
          >
            <PanelHeader
              icon={<FileText aria-hidden="true" />}
              title={t("brief.placeholder.title")}
              actions={<Badge variant="brand">{t("brief.phaseBadge")}</Badge>}
            />
            <PanelBody className="space-y-3 p-4">
              <p className="text-xs leading-relaxed text-secondary">
                {t("brief.placeholder.body")}
              </p>
              <section
                aria-label={t("brief.planned.heading")}
                className="space-y-1.5 rounded-sm border border-subtle bg-panel-raised p-2.5"
              >
                <h2 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                  {t("brief.planned.heading")}
                </h2>
                <ul role="list" className="space-y-1.5">
                  {(
                    ["brief.planned.1", "brief.planned.2", "brief.planned.3"] as const
                  ).map((key) => (
                    <li
                      key={key}
                      className="flex items-start gap-1.5 text-xs leading-snug text-secondary"
                    >
                      {key === "brief.planned.2" ? (
                        <Network
                          className="mt-0.5 size-3.5 shrink-0 text-brand"
                          aria-hidden="true"
                        />
                      ) : (
                        <CheckCircle2
                          className="mt-0.5 size-3.5 shrink-0 text-brand"
                          aria-hidden="true"
                        />
                      )}
                      <span>{t(key)}</span>
                    </li>
                  ))}
                </ul>
              </section>
              <p
                role="note"
                className="flex items-start gap-1.5 rounded-sm border border-info-border bg-info-bg px-2 py-1.5 text-[11px] text-info"
              >
                <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
                <span>{t("brief.noDataNote")}</span>
              </p>
              <p className="text-[11px] text-muted">{t("brief.keyboardHint")}</p>
              <div className="flex flex-wrap items-center gap-2">
                {onBackToHub ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={onBackToHub}
                    className="motion-reduce:transition-none"
                  >
                    <ArrowLeft className="size-3.5" aria-hidden="true" />
                    {t("brief.backToHub")}
                  </Button>
                ) : null}
              </div>
            </PanelBody>
            <PanelFooter className="flex-wrap" aria-label={t("brief.status.label")}>
              <span className="inline-flex items-center gap-1.5">
                <span
                  aria-hidden="true"
                  className={cn(
                    "size-1.5 rounded-full",
                    CONNECTION_DOT[connection] ?? "bg-muted",
                  )}
                />
                <Badge variant={connectionTone}>{connectionLabel}</Badge>
              </span>
              <span className="min-w-0 truncate text-[11px] text-muted">
                {t("brief.project.label")}:{" "}
                {project
                  ? t("brief.project.current", { project: project.name })
                  : t("brief.project.none")}
              </span>
              <span className="font-mono text-[11px] text-muted">
                {t("brief.status.version", { version })}
              </span>
            </PanelFooter>
          </Panel>
        ) : (
          <BriefWorkspace
            {...navigation}
            canReviewBrief={canReviewBrief && !offline}
            key={JSON.stringify([accountId, project?.id, navigation.initialBriefId, navigation.initialRevision,
              navigation.initialNodeId, navigation.initialScreen, navigation.initialStudyId,
              navigation.initialVariantId, navigation.initialSelection, navigation.showContents])}
            accountId={accountId}
            canManageDocuments={canManageDocuments}
            discardRecoveryRef={discardRecoveryRef}
            api={api}
            project={project}
            locale={locale}
            t={t}
            onBackToHub={onBackToHub}
            onDirtyChange={onDirtyChange}
            onOpenTask={onOpenTask}
          />
        )}
      </main>
    </div>
  );
}

interface WorkspaceProps extends Pick<BriefModuleProps,
  | "showContents" | "initialBriefId" | "initialRevision" | "initialNodeId" | "initialScreen"
  | "initialStudyId" | "initialVariantId" | "initialSelection" | "onClearTarget"
  | "onCreateDesignStudy" | "onOpenDesignStudy" | "openStudyOnCreate"
> {
  canReviewBrief: boolean;
  discardRecoveryRef?: BriefModuleProps["discardRecoveryRef"];
  accountId?: string;
  canManageDocuments?: boolean;
  onDirtyChange?: BriefModuleProps["onDirtyChange"];
  api: BriefApi;
  project: BriefProjectContext | null;
  locale: BriefLocale;
  t: (key: BriefMessageKey, params?: Record<string, string | number>) => string;
  onBackToHub?: () => void;
  onOpenTask?: (taskId: string) => void;
}

function BriefWorkspace({ api, project, locale, t, onBackToHub, onOpenTask, onDirtyChange, accountId, canManageDocuments, canReviewBrief, discardRecoveryRef,
  showContents, initialBriefId, initialRevision, initialNodeId, initialScreen, initialStudyId,
  initialVariantId, initialSelection, onClearTarget, onCreateDesignStudy, onOpenDesignStudy, openStudyOnCreate }: WorkspaceProps) {
  const [briefs, setBriefs] = React.useState<DocumentItem[]>([]);
  const [manage, setManage] = React.useState(false);
  const [nextBrief, setNextBrief] = React.useState<string>();
  const [loading, setLoading] = React.useState(true);
  const initialEntry = React.useRef(!showContents && !initialBriefId);
  const [targetMissing, setTargetMissing] = React.useState(false);
  const [targetLoading, setTargetLoading] = React.useState(Boolean(initialBriefId));
  const request = React.useRef(0);
  const [loadError, setLoadError] = React.useState<string | null>(null);
  const [newTitle, setNewTitle] = React.useState("");
  const [imported, setImported] = React.useState<ReturnType<typeof parseJourney>>();
  const importInput = React.useRef<HTMLInputElement>(null);
  const [reading, setReading] = React.useState(false);
  const [creating, setCreating] = React.useState(false);
  const [activeBrief, setActiveBrief] = React.useState<BriefDocumentView | null>(null);
  const [editorPending, setEditorPending] = React.useState(false);
  // Opening a document hides the creation form without discarding its inputs.
  const creationPending = Boolean(newTitle || imported || reading || creating);
  const pending = creationPending || editorPending;
  const dirtyListener = React.useRef(onDirtyChange);
  React.useLayoutEffect(() => {
    dirtyListener.current = onDirtyChange;
  }, [onDirtyChange]);
  React.useLayoutEffect(() => {
    dirtyListener.current?.(pending);
  }, [pending]);
  React.useLayoutEffect(() => () => dirtyListener.current?.(false), []);

  const projectId = project?.id;
  const loadBriefs = React.useCallback(async (cursor?: string, legacy = false) => {
    if (!projectId) return;
    const generation = ++request.current;
    setLoading(true);
    setLoadError(null);
    try {
      const {items, next} = await fetchContents(api, projectId, cursor, legacy);
      if (generation !== request.current) return;
      const ids = new Set(items.map(item => item.id));
      setBriefs(old => cursor ? [...old.filter(b => !ids.has(b.id)), ...items] : items);
      setNextBrief(next);
      if (initialEntry.current && !cursor) {
        const start = startDocument(items, next);
        if (start) {
          const doc = start.legacy ?? await api.getBrief(projectId, start.id);
          if (generation !== request.current) return;
          setActiveBrief(doc);
        }
      }
      initialEntry.current = false;
    } catch (error) {
      if (generation === request.current) setLoadError(errorMessage(error, t));
    } finally {
      if (generation === request.current) setLoading(false);
    }
  }, [api, projectId, t]);

  React.useEffect(() => {
    void loadBriefs();
    return () => { request.current++; };
  }, [loadBriefs]);

  React.useEffect(() => {
    if (!initialBriefId || !projectId) return;
    let cancelled = false;
    api.getBrief(projectId, initialBriefId).then(doc => {
      if (cancelled) return;
      if (doc.id === initialBriefId && doc.project_id === projectId && !doc.archived_at) setActiveBrief(doc);
      else setTargetMissing(true);
    }).catch(() => {
      if (!cancelled) setTargetMissing(true);
    }).finally(() => {
      if (!cancelled) setTargetLoading(false);
    });
    return () => { cancelled = true; };
  }, [api, projectId, initialBriefId]);

  const returnToProjectContent = () => {
    setTargetMissing(false);
    setActiveBrief(null);
    onClearTarget?.();
  };

  if (!project) {
    return (
      <div className="flex flex-1 items-center justify-center p-4">
        <Panel bordered className="w-full max-w-md" data-brief-state="no-project">
          <PanelBody className="p-4 text-xs text-secondary">
            {t("brief.workspace.noProject")}
          </PanelBody>
        </Panel>
      </div>
    );
  }

  if (targetMissing) {
    return (
      <div className="flex flex-1 items-center justify-center p-4">
        <Panel bordered className="w-full max-w-md" data-brief-state="target-missing">
          <PanelBody className="space-y-2 p-4 text-xs text-secondary">
            <p role="alert" className="text-sm font-semibold text-primary">
              {t("brief.target.missing")}
            </p>
            <Button
              variant="secondary"
              size="sm"
              onClick={returnToProjectContent}
              data-brief-return-to-content="true"
              className="motion-reduce:transition-none"
            >
              <ArrowLeft className="size-3.5" aria-hidden="true" />
              {t("brief.target.returnToContent")}
            </Button>
          </PanelBody>
        </Panel>
      </div>
    );
  }

  if (targetLoading && !activeBrief) {
    return (
      <div className="flex flex-1 items-center justify-center p-4 text-xs text-secondary">
        <Loader2 className="mr-1.5 size-3.5 animate-spin text-brand" aria-hidden="true" />
        {t("brief.workspace.loadingBrief")}
      </div>
    );
  }

  if (activeBrief) {
    const isTargeted = Boolean(initialBriefId && activeBrief.id === initialBriefId);
    const updateSummary = (brief: BriefDocumentView) => {
      setBriefs(old => old.map(item => item.id !== brief.id || item.revision > brief.revision ? item :
        item.legacy ? legacyItem(brief) : { ...item, title: brief.title, status: brief.status,
          updated_at: brief.updated_at, revision: brief.revision }));
    };
    return (
      <BriefEditor
        api={api}
        canReviewBrief={canReviewBrief}
        project={project}
        accountId={accountId}
        locale={locale}
        discardRecoveryRef={discardRecoveryRef}
        isReference={activeBrief.is_reference ?? briefs.some(b => b.id === activeBrief.id && b.is_reference)}
        initialBrief={activeBrief}
        creationPending={creationPending}
        onPendingChange={setEditorPending}
        t={t}
        onBack={() => {
          setActiveBrief(null);
          if (isTargeted) onClearTarget?.();
          if (activeBrief.archived_at) void loadBriefs();
          else updateSummary(activeBrief);
        }}
        focusNodeId={isTargeted ? initialNodeId : undefined}
        linkedRevision={isTargeted ? initialRevision : undefined}
        linkedStudyId={isTargeted ? initialStudyId : undefined}
        linkedVariantId={isTargeted ? initialVariantId : undefined}
        linkedScreen={isTargeted ? initialScreen : undefined}
        initialSelection={isTargeted ? initialSelection : undefined}
        onCreateDesignStudy={onCreateDesignStudy}
        openStudyOnCreate={openStudyOnCreate}
        onOpenDesignStudy={onOpenDesignStudy}
        onSaved={(brief) => {
          // A review can finish after the user confirmed Back. Refresh the list without reopening it.
          updateSummary(brief);
          setActiveBrief(current => current?.id === brief.id && current.revision <= brief.revision ? brief : current);
        }}
        onOpenTask={onOpenTask}
      />
    );
  }

  const createBrief = async (journey?: ReturnType<typeof parseJourney>) => {
    const title = newTitle.trim();
    // Both actions replace the editor. A late creation must never displace
    // unsent feedback in a document that finished opening in the meantime.
    if (loading || creating || (!journey && !title)) return;
    setCreating(true);
    setLoadError(null);
    try {
      const created = await api.createBrief(project.id, journey ?? {
        title,
        description: "",
        graph: { nodes: [], edges: [] },
        sketches: [],
      });
      if (journey) setImported(undefined);
      else setNewTitle("");
      initialEntry.current = false;
      setActiveBrief(created);
      await loadBriefs();
    } catch (error) {
      setLoadError(errorMessage(error, t));
    } finally {
      setCreating(false);
    }
  };

  const openDocument = async (item: DocumentItem) => {
    if (creating || loading) return;
    if (item.legacy) { setActiveBrief(item.legacy); return; }
    const generation = ++request.current;
    setLoading(true);
    setLoadError(null);
    try {
      const doc = await api.getBrief(project.id, item.id);
      if (generation === request.current) setActiveBrief(doc);
    } catch (error) {
      if (generation === request.current) setLoadError(errorMessage(error, t));
    } finally {
      if (generation === request.current) setLoading(false);
    }
  };
  const classify = async (item: DocumentItem, primary: boolean, reference: boolean) => {
    if (!api.classifyBrief || !canManageDocuments || loading) return;
    setLoading(true);
    try {
      await api.classifyBrief(project.id, item.id, {
        expected_revision:item.revision, is_primary:primary, is_reference:reference,
      });
      await loadBriefs();
    } catch (error) {
      setLoadError(errorMessage(error,t));
      setLoading(false);
    }
  };
  const primary = startDocument(briefs, nextBrief);
  const ordered = primary ? [primary, ...briefs.filter(item => item !== primary)] : briefs;
  const formatter = new Intl.DateTimeFormat(locale === "cs" ? "cs-CZ" : "en-GB", {
    dateStyle: "medium", timeStyle: "short",
  });
  const purpose = (brief: DocumentItem) => {
    if (brief === primary) return t(brief.has_journeys ? "brief.primary" : "brief.primaryDocument");
    const scope = brief.app_scope;
    if (scope === "cross") return t("brief.shared");
    if (scope && ["admin", "business", "public"].includes(scope))
      return t("brief.portal", { app: scope.charAt(0).toUpperCase() + scope.slice(1) });
    return t("brief.other");
  };
  return (
    <div
      data-brief-workspace-view="list"
      data-update-pending={creationPending}
      className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
    >
      <div className="flex shrink-0 flex-wrap items-center gap-2 border-b border-subtle bg-panel px-3 py-2">
        <h2 className="text-sm font-semibold text-primary">{t("brief.contents")}</h2>
        {!loading && !loadError && <Badge variant="outline">{t("brief.count", { count: `${briefs.length}${nextBrief ? "+" : ""}` })}</Badge>}
        <div className="ml-auto flex items-center gap-1.5">
          {onBackToHub ? (
            <Button variant="ghost" size="xs" onClick={onBackToHub}>
              <ArrowLeft className="size-3" aria-hidden="true" />
              {t("brief.backToHub")}
            </Button>
          ) : null}
          <Button variant="ghost" size="xs" onClick={() => void loadBriefs()} disabled={loading}>
            {t(loadError ? "brief.workspace.retry" : "brief.refresh")}
          </Button>
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-auto p-3">
       <div className="mx-auto flex max-w-5xl flex-col gap-3">
        <details className="rounded-lg border border-subtle bg-panel p-3" open={!briefs.length && !loading && !loadError}>
         <summary className="cursor-pointer text-sm font-medium text-brand focus-visible:outline-focus-ring">{t("brief.add")}</summary>
         <Panel className="mt-2 max-w-lg" data-brief-list-create="true">
          <PanelBody className="space-y-2 p-3">
            <label className="block space-y-1 text-[11px] text-secondary">
              <span>{t("brief.workspace.name")}</span>
              <Input
                aria-label={t("brief.workspace.name")}
                disabled={creating}
                value={newTitle}
                onChange={(event) => setNewTitle(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") void createBrief();
                }}
              />
            </label>
            <Button
              size="sm"
              onClick={() => void createBrief()}
              disabled={loading || creating || newTitle.trim().length === 0}
            >
              {creating ? t("brief.workspace.creating") : t("brief.workspace.create")}
            </Button>
            <label className="block space-y-2 border-t border-subtle pt-3 text-xs text-secondary">
              {t("brief.journey.import")}
              <input ref={importInput} className="block w-full text-[11px]" type="file" accept=".json" disabled={creating || reading}
                onChange={async event => {
                  const file = event.target.files?.[0];
                  setImported(undefined);
                  if (!file) return;
                  setReading(true);
                  setLoadError(null);
                  try {
                    if (file.size > 8 * 1024 ** 2) throw new Error();
                    setImported(parseJourney(await file.text()));
                  } catch { setLoadError(t("brief.journey.invalid")); }
                  finally { setReading(false); }
                }} />
            </label>
            {imported && <>
              <p className="break-words text-xs">{imported.title} → {project.name}</p>
              <Button size="sm" disabled={loading || creating} onClick={() => void createBrief(imported)}>
                {t("brief.journey.create")}
              </Button>
              <Button size="sm" variant="secondary" disabled={creating} onClick={() => {
                if (importInput.current) importInput.current.value = "";
                setImported(undefined);
              }}>
                {t("brief.journey.clear")}
              </Button>
            </>}
          </PanelBody>
         </Panel>
        </details>

        <section data-brief-list="true">
          {canManageDocuments && api.classifyBrief && briefs.some(b => !b.legacy) && (
            <div className="mb-4 flex flex-wrap items-center gap-3">
              <Button size="sm" variant="secondary" aria-pressed={manage} onClick={() => setManage(!manage)}>
                {t("brief.manage")}
              </Button>
              {manage && <p className="text-sm text-secondary">{t("brief.manageHint")}</p>}
            </div>
          )}
            {loadError ? (
              <p
                role="alert"
                className="mb-2 rounded-sm border border-danger-border bg-danger-bg px-2 py-1.5 text-[11px] text-danger"
              >
                {loadError}
              </p>
            ) : null}
            {loading ? (
              <p className="flex items-center gap-1.5 p-2 text-xs text-secondary">
                <Loader2 className="size-3.5 animate-spin text-brand" aria-hidden="true" />
                {t("brief.workspace.loading")}
              </p>
            ) : briefs.length === 0 ? (
              !loadError && <WorkspaceEmpty icon={FileText} title={t("brief.workspace.empty")} />
            ) : (
              <ul role="list" className="grid gap-3 md:grid-cols-2">
                {ordered.map((brief) => (
                  <li
                    key={brief.id}
                    data-brief-id={brief.id}
                    className={cn("flex min-w-0 flex-wrap items-center gap-3 rounded-lg border p-5",
                      brief === primary ? "border-brand bg-selected md:col-span-2" : "border-subtle bg-panel")}
                  >
                    <div className="min-w-0 basis-full space-y-1">
                      <p className="text-sm font-medium text-brand">{purpose(brief)}</p>
                      <h3 className="break-words text-base font-semibold text-primary">{brief.title}</h3>
                      <p className="text-xs text-secondary">
                        {t("brief.workspace.revision", { revision: brief.revision })} ·{" "}
                        {t("brief.workspace.updated", { time: Number.isFinite(Date.parse(brief.updated_at)) ? formatter.format(new Date(brief.updated_at)) : brief.updated_at })}
                      </p>
                    </div>
                    <Badge variant={STATUS_TONE[brief.status]}>
                      {t(`brief.status.${brief.status}` as BriefMessageKey)}
                    </Badge>
                    {brief.is_reference && <Badge variant="outline">{t("brief.reference")}</Badge>}
                    {manage && canManageDocuments && !brief.legacy && brief.is_primary &&
                      <Button size="sm" variant="secondary" onClick={() => void classify(brief,false,false)}>
                        {t("brief.unsetPrimary")}
                      </Button>}
                    {manage && canManageDocuments && !brief.legacy && !brief.is_primary && <>
                      {!brief.is_reference && <Button size="sm" variant="secondary"
                        onClick={() => void classify(brief,true,false)}>{t("brief.setPrimary")}</Button>}
                      <Button size="sm" variant="secondary" onClick={() => void classify(brief,false,!brief.is_reference)}>
                        {t(brief.is_reference ? "brief.editable" : "brief.makeReference")}
                      </Button>
                    </>}
                    <Button
                      variant={brief === primary ? "primary" : "secondary"}
                      className="ml-auto"
                      size="sm"
                      aria-label={`${t("brief.workspace.open")}: ${brief.title}`}
                      disabled={creating}
                      onClick={() => void openDocument(brief)}
                    >
                      {t("brief.workspace.open")}
                    </Button>
                  </li>
                ))}
              </ul>
            )}
            {nextBrief && !loading && <Button size="xs" onClick={() => void loadBriefs(nextBrief, !!briefs[0]?.legacy)}>
              {t("brief.journey.more")}
            </Button>}
        </section>
       </div>
      </div>
    </div>
  );
}

import { useBriefRecovery } from "./BriefRecovery";

interface EditorProps {
  canReviewBrief: boolean;
  discardRecoveryRef?: BriefModuleProps["discardRecoveryRef"];
  accountId?: string;
  locale?: BriefLocale;
  isReference?: boolean;
  creationPending: boolean;
  onPendingChange: (pending: boolean) => void;
  api: BriefApi;
  project: BriefProjectContext;
  initialBrief: BriefDocumentView;
  t: (key: BriefMessageKey, params?: Record<string, string | number>) => string;
  onBack: () => void;
  onSaved: (brief: BriefDocumentView) => void;
  onOpenTask?: (taskId: string) => void;
  focusNodeId?: string;
  linkedRevision?: number;
  linkedStudyId?: string;
  linkedVariantId?: string;
  linkedScreen?: string;
  initialSelection?: BriefDesignStudyState;
  onCreateDesignStudy?: BriefDesignStudyHandler;
  openStudyOnCreate?: boolean;
  onOpenDesignStudy?: (target: BriefNavigationTarget) => void;
}

function sameSelection(left: readonly string[], right: readonly string[]): boolean {
  if (left.length !== right.length) return false;
  return left.every((id, index) => id === right[index]);
}

function BriefEditor(props: EditorProps) {
  const identity = JSON.stringify([props.accountId, props.project.id, props.initialBrief.id]);
  return <BriefEditorSession key={`${identity}:${Boolean(props.isReference)}`} {...props} />;
}

function BriefEditorSession({
  canReviewBrief,
  accountId,
  locale = "en",
  isReference = false,
  discardRecoveryRef,
  api,
  project,
  initialBrief,
  creationPending,
  onPendingChange,
  t,
  onBack,
  onSaved,
  onOpenTask,
  focusNodeId,
  linkedRevision,
  linkedStudyId,
  linkedVariantId,
  linkedScreen: requestedScreen,
  initialSelection,
  onCreateDesignStudy,
  openStudyOnCreate,
  onOpenDesignStudy,
}: EditorProps) {
  const [content, setContent] = React.useState<BriefContentView>(() =>
    cloneContent(initialBrief),
  );
  const [view, setView] = React.useState<"environment" | "classic">(() =>
    !(requestedScreen === "brief_editor" && focusNodeId && initialBrief.graph.nodes.some(n => n.id === focusNodeId)) && workspaceHasContent(initialBrief.workspace) ? "environment" : "classic",
  );
  const [revision, setRevision] = React.useState(initialBrief.revision);
  // An old URL contains a frame position in a different snapshot. Resolve against
  // the exact head we loaded before mounting a viewer or requesting any original.
  const [resolved, setResolved] = React.useState<{revision: number; screen?: string}>();
  const recheck = requestedScreen?.startsWith("journeys:") && linkedRevision !== revision;
  React.useEffect(() => {
    if (!recheck) return;
    let active = true;
    const resolve = async () => {
      const link = linkedStudyId && await api.resolveStudyLink?.(project.id, linkedStudyId);
      if (link && link.target_available && link.project_id === project.id && link.brief_id === initialBrief.id &&
          link.study_id === linkedStudyId && link.node_id === focusNodeId && link.brief_revision === linkedRevision &&
          link.current_brief_revision === revision && /^journeys:\d+$/.test(link.screen)) return link.screen;
    };
    void resolve().catch(() => undefined).then(screen => {
      if (active) setResolved({ revision, screen });
    });
    return () => { active = false; };
  }, [api, recheck, project.id, initialBrief.id, linkedStudyId, focusNodeId, linkedRevision, revision]);
  const linkedScreen = recheck ? resolved?.screen : requestedScreen;
  const [status, setStatus] = React.useState<BriefStatus>(initialBrief.status);
  const [archived, setArchived] = React.useState(Boolean(initialBrief.archived_at));
  const [dirty, setDirty] = React.useState(false);
  const [confirmBack, setConfirmBack] = React.useState(false);
  const [saving, setSaving] = React.useState(false);
  const [conflict, setConflict] = React.useState(false);
  const [notice, setNotice] = React.useState<string | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const [selectedIds, setSelectedIds] = React.useState<string[]>([]);
  const [zoom, setZoom] = React.useState(1);
  const [pan, setPan] = React.useState({ x: 0, y: 0 });
  const [addKind, setAddKind] = React.useState<BriefNodeKind>("task");
  const [edgeKind, setEdgeKind] = React.useState<BriefEdgeKind>("flow");
  const [connectMode, setConnectMode] = React.useState(false);
  const [connectSource, setConnectSource] = React.useState<string | null>(null);
  const [undoStack, setUndoStack] = React.useState<BriefContentView[]>([]);
  const [redoStack, setRedoStack] = React.useState<BriefContentView[]>([]);
  const [revisions, setRevisions] = React.useState<BriefRevisionView[]>([]);
  const [nextRevision, setNextRevision] = React.useState<string>();
  const [revisionsLoading, setRevisionsLoading] = React.useState(false);
  const [linkRows, setLinkRows] = React.useState<BriefLinkView[]>([]);
  const links = initialBrief.project_id === project.id
    ? linkRows.filter(row => row.brief_id === initialBrief.id && row.revision === revision) : [];
  const [preview, setPreview] = React.useState<BriefLinkView | null>(null);
  const linkRequest = React.useRef(0);
  const [reviews, setReviews] = React.useState<BriefReviewView[]>([]);
  const studyAttempt = React.useRef<{ scope: string; key: string } | null>(null);

  const dragRef = React.useRef<{
    nodeId: string;
    startX: number;
    startY: number;
    originX: number;
    originY: number;
    moved: boolean;
  } | null>(null);
  const svgRef = React.useRef<SVGSVGElement | null>(null);
  const snapshotRef = React.useRef(content);
  snapshotRef.current = content;

  const locked = isReference || status === "in_review" || archived;
  const linksLocked = locked || status === "approved";
  const scope = !locked && accountId?.trim() && project.id && initialBrief.id && initialBrief.project_id === project.id
    ? `atrium.brief.draft.v1:${JSON.stringify([accountId, project.id, initialBrief.id])}` : null;
  const recovery = useBriefRecovery(scope, revision, initialBrief, content, dirty, locale);
  const clearDraft = recovery.clear;
  React.useLayoutEffect(() => {
    // Discarding an inline draft must leave an unopened recovery copy intact.
    if (!discardRecoveryRef || !dirty) return;
    discardRecoveryRef.current = clearDraft;
    return () => { discardRecoveryRef.current = null; };
  }, [discardRecoveryRef, clearDraft, dirty]);

  const loadRevisions = React.useCallback(async (cursor?: string) => {
    setRevisionsLoading(true);
    try {
      const page = await api.listRevisions(project.id, initialBrief.id, { limit: 2, cursor });
      const rows = page.items.map(item => ({ ...item, content: { ...item.content, workspace: undefined } }));
      setRevisions(old => cursor ? [...old, ...rows] : rows);
      setNextRevision(page.next_cursor);
    } catch {
      // Revision history is non-critical; keep the editor usable.
      if (!cursor) setRevisions([]);
    } finally {
      setRevisionsLoading(false);
    }
  }, [api, project.id, initialBrief.id, t]);

  const refreshLinks = React.useCallback(async (preserveFallback = false) => {
    const request = ++linkRequest.current;
    if (!preserveFallback) setPreview(null);
    try {
      const { items } = await api.listLinks(project.id, initialBrief.id);
      if (request !== linkRequest.current) return;
      setLinkRows(old => preserveFallback && JSON.stringify(old) === JSON.stringify(items) ? old : items);
    } catch {
      if (request === linkRequest.current) setLinkRows([]);
    }
  }, [api, project.id, initialBrief.id]);
  const checkFallback = React.useCallback(() => void refreshLinks(true), [refreshLinks]);
  React.useEffect(() => {
    void refreshLinks();
    return () => { linkRequest.current++; };
  }, [refreshLinks, revision]);

  React.useEffect(() => {
    if (!preview) return;
    const close = () => setPreview(null);
    const expire = () => void refreshLinks();
    const timer = window.setTimeout(expire, 60_000);
    document.addEventListener("visibilitychange", close);
    window.addEventListener("focus", expire);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", close);
      window.removeEventListener("focus", expire);
    };
  }, [preview, refreshLinks]);

  const historyRequest = React.useRef(0);
  const loadReviews = React.useCallback(async (afterDecision = false) => {
    const request = ++historyRequest.current;
    try {
      const reviewPage = await api.listReviews(project.id, initialBrief.id);
      if (request === historyRequest.current) {
        setReviews(reviewPage.items.filter(row => row.project_id === project.id && row.brief_id === initialBrief.id));
      }
    } catch (failure) {
      if (afterDecision && request === historyRequest.current) throw failure;
    }
  }, [api, project.id, initialBrief.id]);

  React.useEffect(() => {
    void loadRevisions();
    void loadReviews();
  }, [loadRevisions, loadReviews]);

  React.useEffect(() => {
    const nodes = snapshotRef.current.graph.nodes;
    const exists = (id: string) => nodes.some((node) => node.id === id);
    const safeSelection = normalizeBriefSelectionState(initialSelection);
    const desired: string[] = [];
    for (const id of safeSelection?.selected_node_ids ?? []) {
      if (exists(id) && !desired.includes(id)) {
        desired.push(id);
      }
    }
    const sketchId = safeSelection?.selected_sketch_id;
    if (!desired.length && typeof sketchId === "string" && sketchId.length > 0) {
      const sketchNode =
        nodes.find((node) => node.id === focusNodeId && node.sketch_id === sketchId) ??
        nodes.find((node) => node.sketch_id === sketchId) ??
        nodes.find((node) => node.id === sketchId);
      if (sketchNode && !desired.includes(sketchNode.id)) {
        desired.push(sketchNode.id);
      }
    }
    if (desired.length === 0 && focusNodeId && exists(focusNodeId)) {
      desired.push(focusNodeId);
    }
    setSelectedIds((current) => (sameSelection(current, desired) ? current : desired));
  }, [focusNodeId, initialSelection, initialBrief.id]);

  const pushUndo = React.useCallback(() => {
    setUndoStack((stack) => [...stack.slice(-49), cloneContent(snapshotRef.current)]);
    setRedoStack([]);
  }, []);

  const applyChange = React.useCallback(
    (mutator: (draft: BriefContentView) => void) => {
      if (locked) return;
      pushUndo();
      setContent((current) => {
        const next = cloneContent(current);
        mutator(next);
        return next;
      });
      setDirty(true);
      setNotice(null);
    },
    [pushUndo, locked],
  );

  const undo = React.useCallback(() => {
    if (locked) return;
    setUndoStack((stack) => {
      if (stack.length === 0) return stack;
      const previous = stack[stack.length - 1]!;
      setRedoStack((redo) => [...redo.slice(-49), cloneContent(snapshotRef.current)]);
      setContent(previous);
      setDirty(true);
      return stack.slice(0, -1);
    });
  }, [locked]);

  const redo = React.useCallback(() => {
    if (locked) return;
    setRedoStack((stack) => {
      if (stack.length === 0) return stack;
      const next = stack[stack.length - 1]!;
      setUndoStack((undoStackValue) => [
        ...undoStackValue.slice(-49),
        cloneContent(snapshotRef.current),
      ]);
      setContent(next);
      setDirty(true);
      return stack.slice(0, -1);
    });
  }, [locked]);

  const applyServerBrief = React.useCallback(
    (brief: BriefDocumentView, keepEdits = false) => {
      if (!keepEdits) {
        clearDraft();
        setContent((current) => {
          const next = cloneContent(brief);
          if (next.workspace === undefined && current.workspace !== undefined) {
            next.workspace = cloneWorkspace(current.workspace);
          }
          return next;
        });
        setDirty(false);
        setSelectedIds([]);
      }
      setRevision(brief.revision);
      setStatus(brief.status);
      setArchived(Boolean(brief.archived_at));
      setConflict(false);
      onSaved(brief);
      void loadRevisions();
      void loadReviews();
      if (brief.revision === revision) void refreshLinks();
    },
    [onSaved, loadRevisions, loadReviews, refreshLinks, revision, clearDraft],
  );

  const save = React.useCallback(async (workspaceOnly = false) => {
    if (saving || locked) return;
    setSaving(true);
    setConflict(false);
    setError(null);
    try {
      const updated = await api.updateBrief(
        project.id,
        initialBrief.id,
        workspaceOnly ? { workspace: content.workspace ?? {} } : {
          title: content.title,
          description: content.description,
          graph: content.graph,
          sketches: content.sketches,
          ...(content.workspace !== undefined ? { workspace: content.workspace } : {}),
        },
        revision,
      );
      // Advance the server revision without replacing edits made after the request started.
      const keepEdits = snapshotRef.current !== content;
      applyServerBrief(updated, keepEdits);
      if (!keepEdits) setNotice(t("brief.editor.saved"));
    } catch (failure) {
      if (failure instanceof BriefApiError && failure.isRevisionConflict) {
        setConflict(true);
      } else {
        setError(errorMessage(failure, t));
      }
    } finally {
      setSaving(false);
    }
  }, [api, project.id, initialBrief.id, content, revision, saving, locked, applyServerBrief, t]);

  const applyWorkspaceChange = React.useCallback((next: BriefWorkspaceView) => {
    if (locked) return;
    setContent((current) => ({
      ...current,
      // Workspace mutators already produce a new immutable workspace; graph/sketches are
      // untouched here, so avoid a second full deep clone of a multi-megabyte workspace.
      workspace: next,
    }));
    // Workspace edits are outside the classic graph undo stack; clear it so a later classic
    // Undo cannot silently discard environment edits.
    setUndoStack([]);
    setRedoStack([]);
    setDirty(true);
    setNotice(null);
    setError(null);
  }, [locked]);

  const saveWorkspace = () => {
    // Keep workspace-only patches small, but save both editors atomically after mixed edits.
    const workspaceOnly = content.title === initialBrief.title &&
      content.description === initialBrief.description &&
      JSON.stringify(content.graph) === JSON.stringify(initialBrief.graph) &&
      JSON.stringify(content.sketches) === JSON.stringify(initialBrief.sketches);
    return save(workspaceOnly);
  };

  const reloadLatest = async () => {
    setError(null);
    try {
      const latest = await api.getBrief(project.id, initialBrief.id);
      // Reload may discard only the draft visible when the user requested it.
      // Keep the conflict and original revision if the draft has since changed.
      if (snapshotRef.current !== content) return;
      applyServerBrief(latest);
    } catch (failure) {
      setError(errorMessage(failure, t));
    }
  };

  const archive = async () => {
    if (locked) return;
    setError(null);
    try {
      const updated = await api.archiveBrief(project.id, initialBrief.id, revision);
      setArchived(true);
      setRevision(updated.revision);
      onSaved(updated);
      setNotice(t("brief.editor.archiveDone"));
    } catch (failure) {
      if (failure instanceof BriefApiError && failure.isRevisionConflict) {
        setConflict(true);
      } else {
        setError(errorMessage(failure, t));
      }
    }
  };

  const addNode = () => {
    const existing = content.graph.nodes.map((node) => node.id);
    const id = uniqueId("node", existing);
    const index = content.graph.nodes.length;
    const sketchId = addKind === "sketch" ? uniqueId("sketch", content.sketches.map((s) => s.id)) : undefined;
    const node: BriefNodeView = {
      id,
      kind: addKind,
      title: `${t("brief.editor.newNodeTitle")} ${index + 1}`,
      text: "",
      x: clamp01(0.15 + ((index % 5) * 0.14)),
      y: clamp01(0.15 + (Math.floor(index / 5) % 4) * 0.18),
      acceptance_criteria: [],
      dependencies: [],
      ...(sketchId ? { sketch_id: sketchId } : {}),
    };
    applyChange((draft) => {
      draft.graph.nodes.push(node);
      if (sketchId) {
        draft.sketches.push({
          id: sketchId,
          title: `${t("brief.editor.sketchTitle")} ${index + 1}`,
          canvas_width: 640,
          canvas_height: 480,
          shapes: [],
        });
      }
    });
    setSelectedIds([id]);
  };

  const deleteNodes = (ids: string[]) => {
    if (ids.length === 0) return;
    const remove = new Set(ids);
    applyChange((draft) => {
      draft.graph.nodes = draft.graph.nodes
        .filter((node) => !remove.has(node.id))
        .map((node) => ({
          ...node,
          dependencies: node.dependencies.filter((dep) => !remove.has(dep)),
          parent_node_id:
            node.parent_node_id && remove.has(node.parent_node_id)
              ? undefined
              : node.parent_node_id,
        }));
      draft.graph.edges = draft.graph.edges.filter(
        (edge) => !remove.has(edge.from) && !remove.has(edge.to),
      );
    });
    setSelectedIds((current) => current.filter((id) => !remove.has(id)));
  };

  const handleNodeClick = (nodeId: string, event: React.MouseEvent | React.KeyboardEvent) => {
    if (connectMode) {
      event.stopPropagation();
      if (!connectSource) {
        setConnectSource(nodeId);
        setSelectedIds([nodeId]);
        return;
      }
      if (connectSource === nodeId) {
        setConnectSource(null);
        return;
      }
      const source = connectSource;
      const existing = content.graph.edges.map((edge) => edge.id);
      const id = uniqueId("edge", existing);
      applyChange((draft) => {
        draft.graph.edges.push({
          id,
          from: source,
          to: nodeId,
          kind: edgeKind,
          label: "",
        });
      });
      setConnectSource(null);
      setConnectMode(false);
      return;
    }
    event.stopPropagation();
    const multi = "shiftKey" in event ? event.shiftKey || event.metaKey || event.ctrlKey : false;
    setSelectedIds((current) => {
      if (multi) {
        return current.includes(nodeId)
          ? current.filter((id) => id !== nodeId)
          : [...current, nodeId];
      }
      return [nodeId];
    });
  };

  const moveNodeBy = (nodeId: string, dx: number, dy: number, recordUndo: boolean) => {
    if (locked) return;
    if (recordUndo) pushUndo();
    setContent((current) => {
      const next = cloneContent(current);
      const node = next.graph.nodes.find((candidate) => candidate.id === nodeId);
      if (!node) return current;
      node.x = clamp01(node.x + dx);
      node.y = clamp01(node.y + dy);
      return next;
    });
    setDirty(true);
  };

  const handleCanvasKeyDown = (event: React.KeyboardEvent<SVGSVGElement>) => {
    const target = event.target as Element | null;
    if (target && target !== svgRef.current && !target.closest("[data-node-id]")) return;
    const key = event.key.toLowerCase();
    if ((event.ctrlKey || event.metaKey) && key === "z") {
      event.preventDefault();
      if (event.shiftKey) redo();
      else undo();
      return;
    }
    if ((event.ctrlKey || event.metaKey) && key === "y") {
      event.preventDefault();
      redo();
      return;
    }
    if ((event.ctrlKey || event.metaKey) && key === "s") {
      event.preventDefault();
      void save();
      return;
    }
    if (event.key === "Escape") {
      setConnectMode(false);
      setConnectSource(null);
      return;
    }
    if (event.key === "Delete" || event.key === "Backspace") {
      if (selectedIds.length > 0) {
        event.preventDefault();
        deleteNodes(selectedIds);
      }
    }
  };

  const handleNodeKeyDown = (event: React.KeyboardEvent<SVGGElement>, node: BriefNodeView) => {
    const key = event.key.toLowerCase();
    if ((event.ctrlKey || event.metaKey) && key === "z") {
      event.preventDefault();
      if (event.shiftKey) redo();
      else undo();
      return;
    }
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      handleNodeClick(node.id, event);
      return;
    }
    if (event.key === "Delete" || event.key === "Backspace") {
      event.preventDefault();
      deleteNodes(selectedIds.includes(node.id) ? selectedIds : [node.id]);
      return;
    }
    const step = 0.02;
    if (event.key === "ArrowRight") {
      event.preventDefault();
      moveNodeBy(node.id, step, 0, true);
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      moveNodeBy(node.id, -step, 0, true);
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      moveNodeBy(node.id, 0, step, true);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      moveNodeBy(node.id, 0, -step, true);
    }
  };

  const handlePointerDown = (event: React.PointerEvent, node: BriefNodeView) => {
    if (connectMode || locked) return;
    event.stopPropagation();
    const multi = event.shiftKey || event.metaKey || event.ctrlKey;
    setSelectedIds((current) => {
      if (multi) {
        return current.includes(node.id)
          ? current.filter((id) => id !== node.id)
          : [...current, node.id];
      }
      return [node.id];
    });
    pushUndo();
    dragRef.current = {
      nodeId: node.id,
      startX: event.clientX,
      startY: event.clientY,
      originX: node.x,
      originY: node.y,
      moved: false,
    };
    try {
      (event.currentTarget as Element).setPointerCapture(event.pointerId);
    } catch {
      // Pointer capture is best-effort in jsdom.
    }
  };

  const handlePointerMove = (event: React.PointerEvent<SVGSVGElement>) => {
    const drag = dragRef.current;
    if (!drag || locked) return;
    const rect = svgRef.current?.getBoundingClientRect();
    const width = rect && rect.width > 0 ? rect.width : 1000;
    const height = rect && rect.height > 0 ? rect.height : 600;
    const dx = ((event.clientX - drag.startX) / width) / zoom;
    const dy = ((event.clientY - drag.startY) / height) / zoom;
    if (dx === 0 && dy === 0) return;
    drag.moved = true;
    setContent((current) => {
      const next = cloneContent(current);
      const node = next.graph.nodes.find((candidate) => candidate.id === drag.nodeId);
      if (!node) return current;
      node.x = clamp01(drag.originX + dx);
      node.y = clamp01(drag.originY + dy);
      return next;
    });
    setDirty(true);
  };

  const handlePointerUp = () => {
    dragRef.current = null;
  };

  const selectedNode =
    selectedIds.length === 1
      ? content.graph.nodes.find((node) => node.id === selectedIds[0]) ?? null
      : null;
  const workspace = content.workspace;
  const workspaceNode = focusNodeId ? workspace?.spec_nodes?.find(n => n.id === focusNodeId) : undefined;
  const frameSource = (workspaceNode?.reference ? workspace?.spec_nodes?.find(n => n.id === workspaceNode.reference) : undefined)
    ?? (workspaceNode?.kind === "action" ? workspace?.spec_nodes?.find(n => n.kind === "screen" && n.id === workspaceNode.parent_id) : undefined)
    ?? workspaceNode;
  const frame = Number(linkedScreen?.split(":")[1] ?? 0);
  const frameMissing = requestedScreen?.startsWith("journeys:") && (!linkedScreen ||
    !/^journeys:\d+$/.test(linkedScreen) || !Array.isArray(frameSource?.frames) || !frameSource.frames[frame]);
  const focusNodeMissing = frameMissing || (view === "environment" ? Boolean(focusNodeId && (
    linkedScreen === "steps" ? !workspace?.steps?.some(n => n.id === focusNodeId) :
    !workspaceNode
  )) : Boolean(
    focusNodeId && !content.graph.nodes.some((node) => node.id === focusNodeId),
  ));
  const linkedRevisionChanged =
    typeof linkedRevision === "number" && linkedRevision !== revision;
  const designAction = (nodeId: string, screen: string, sketchId?: string | null) => {
    const original = linkedStudyId && nodeId === focusNodeId && screen === linkedScreen;
    if (focusNodeMissing || (!original && !onCreateDesignStudy)) return null;
    const step = { projectId: project.id, briefId: initialBrief.id, nodeId, screen };
    return <BriefStudyAction key={JSON.stringify([revision, nodeId, screen, sketchId, dirty, locked])}
      source={{ ...step, briefRevision: revision, state: { selected_node_ids: [nodeId], selected_sketch_id: sketchId ?? null } }}
      original={original ? { ...step, revision: linkedRevision, studyId: linkedStudyId,
        variantId: linkedVariantId, state: initialSelection } : undefined}
      retry={studyAttempt} dirty={dirty} disabled={saving || locked} t={t}
      onCreate={onCreateDesignStudy} onOpen={onOpenDesignStudy} openOnCreate={openStudyOnCreate} />;
  };

  const updateNode = (nodeId: string, update: (node: BriefNodeView) => void) => {
    applyChange((draft) => {
      const node = draft.graph.nodes.find((candidate) => candidate.id === nodeId);
      if (node) update(node);
    });
  };

  const sketchOf = (node: BriefNodeView): BriefSketchView | undefined =>
    node.sketch_id ? content.sketches.find((sketch) => sketch.id === node.sketch_id) : undefined;

  const updateSketch = (sketchId: string, update: (sketch: BriefSketchView) => void) => {
    applyChange((draft) => {
      const sketch = draft.sketches.find((candidate) => candidate.id === sketchId);
      if (sketch) update(sketch);
    });
  };

  const updateShapeGeometry = (
    sketchId: string,
    shapeId: string,
    field: ShapeGeometryField,
    value: number,
  ) => {
    updateSketch(sketchId, (draftSketch) => {
      const target = draftSketch.shapes.find((candidate) => candidate.id === shapeId);
      if (target) target[field] = clamp01(value);
    });
  };

  const addDependency = (nodeId: string, dependencyId: string) => {
    if (!dependencyId || dependencyId === nodeId) return;
    const node = content.graph.nodes.find((candidate) => candidate.id === nodeId);
    if (!node || node.dependencies.includes(dependencyId)) return;
    updateNode(nodeId, (draftNode) => {
      draftNode.dependencies = [...draftNode.dependencies, dependencyId];
    });
  };

  const removeDependency = (nodeId: string, dependencyId: string) => {
    updateNode(nodeId, (draftNode) => {
      draftNode.dependencies = draftNode.dependencies.filter((id) => id !== dependencyId);
    });
  };

  const addShape = (sketch: BriefSketchView, kind: SketchShapeKind) => {
    const id = uniqueId("shape", sketch.shapes.map((shape) => shape.id));
    const shape: SketchShapeView = {
      id,
      kind,
      x: 0.15,
      y: 0.2,
      width: kind === "line" || kind === "arrow" ? 0 : 0.25,
      height: kind === "line" || kind === "arrow" ? 0 : 0.18,
      ...(kind === "line" || kind === "arrow" ? { to_x: 0.45, to_y: 0.35 } : {}),
      label: kind === "text" ? t("brief.editor.shapeLabel") : "",
    };
    updateSketch(sketch.id, (draftSketch) => {
      if (draftSketch.shapes.length < 200) draftSketch.shapes.push(shape);
    });
  };

  // Conversion dialog state
  const [convertOpen, setConvertOpen] = React.useState(false);
  const [convertLoading, setConvertLoading] = React.useState(false);
  const [convertError, setConvertError] = React.useState<string | null>(null);
  const [drafts, setDrafts] = React.useState<ConversionDraftView[]>([]);
  const [conversionEdited, setConversionEdited] = React.useState(false);
  const [committing, setCommitting] = React.useState(false);
  const [commitResult, setCommitResult] = React.useState<ConversionCommitResponse | null>(null);
  const [idempotencyKey, setIdempotencyKey] = React.useState("");

  const openConvert = async () => {
    if (isReference || selectedIds.length === 0) return;
    setConvertOpen(true);
    setConvertLoading(true);
    setConvertError(null);
    setConversionEdited(false);
    setDrafts([]);
    setCommitResult(null);
    setIdempotencyKey(`brief-${initialBrief.id}-${revision}-${uniqueId("conv", [])}`);
    try {
      const preview = await api.previewConversion(project.id, initialBrief.id, selectedIds);
      setDrafts(preview.drafts);
    } catch (failure) {
      setConvertError(errorMessage(failure, t));
    } finally {
      setConvertLoading(false);
    }
  };

  const commitConversion = async () => {
    if (isReference) return;
    setCommitting(true);
    setConvertError(null);
    try {
      const result = await api.commitConversion(
        project.id,
        initialBrief.id,
        drafts,
        revision,
        idempotencyKey,
      );
      setCommitResult(result);
    } catch (failure) {
      setConvertError(errorMessage(failure, t));
    } finally {
      setCommitting(false);
    }
  };

  // Links and review state
  const [linkKind, setLinkKind] = React.useState<BriefLinkKindView>("knowledge_document");
  const [linkTarget, setLinkTarget] = React.useState("");
  const [linkBusy, setLinkBusy] = React.useState(false);
  const [panelError, setPanelError] = React.useState<string | null>(null);
  const [reviewNote, setReviewNote] = React.useState("");
  const [decisionFeedback, setDecisionFeedback] = React.useState("");
  const [reviewBusy, setReviewBusy] = React.useState(false);
  const [reviewError, setReviewError] = React.useState<string | null>(null);
  type ReviewAction = "submit" | "approve" | "requestChanges";
  const [confirmation, setConfirmation] = React.useState<{
    action: ReviewAction;
    revision: number;
    status: BriefStatus;
    title: string;
    feedback: string;
    trigger: HTMLButtonElement;
  } | null>(null);
  const reviewHeading = React.useRef<HTMLHeadingElement>(null);
  const reviewing = React.useRef(false);
  const reviewReadOnly = !canReviewBrief || isReference || archived || linkedRevisionChanged ||
    initialBrief.project_id !== project.id;
  const reviewBlocked = reviewReadOnly || saving || dirty || conflict || linkBusy ||
    initialBrief.revision !== revision || initialBrief.status !== status;
  // Invalidate a pending access check even if the editor is later reopened at the same revision.
  const reviewGeneration = React.useRef(0);
  React.useLayoutEffect(() => {
    setConfirmation(null);
    return () => { reviewGeneration.current++; };
  }, [api, revision, status, reviewBlocked, view]);
  // Navigation can discard inline drafts that Save and document recovery do not cover.
  const environmentDrafts = useEnvironmentDrafts();
  const reviewPending = reviewBusy || Boolean(confirmation || reviewNote || decisionFeedback);
  const conversionPending = committing || (convertOpen && conversionEdited && !commitResult);
  const editorPending = dirty || reviewPending || conversionPending || linkBusy ||
    Boolean(linkTarget) || environmentDrafts.pending;
  const updatePending = creationPending || editorPending;
  React.useLayoutEffect(() => {
    onPendingChange(editorPending);
  }, [editorPending, onPendingChange]);
  React.useLayoutEffect(() => () => onPendingChange(false), [onPendingChange]);

  const addLink = async () => {
    if (linksLocked) return;
    const target = linkTarget.trim();
    if (!target) return;
    setLinkBusy(true);
    setPanelError(null);
    try {
      await api.addLink(project.id, initialBrief.id, linkKind, target, revision);
      setLinkTarget("");
      await refreshLinks();
    } catch (failure) {
      setPanelError(errorMessage(failure, t));
    } finally {
      setLinkBusy(false);
    }
  };

  const removeLink = async (linkId: string) => {
    if (linksLocked) return;
    setPreview(null);
    setLinkBusy(true);
    setPanelError(null);
    try {
      await api.removeLink(project.id, initialBrief.id, linkId);
      await refreshLinks();
    } catch (failure) {
      setPanelError(errorMessage(failure, t));
    } finally {
      setLinkBusy(false);
    }
  };

  const prepareReview = (action: ReviewAction, trigger: HTMLButtonElement) => {
    if (reviewBlocked || reviewing.current || confirmation) return;
    const feedback = (action === "submit" ? reviewNote : decisionFeedback).trim();
    if (action === "requestChanges" && !feedback) {
      setReviewError(t("brief.review.feedbackRequired"));
      return;
    }
    setReviewError(null);
    setConfirmation({ action, revision, status, title: content.title, feedback, trigger });
  };

  const invalidateReviewTarget = () => {
    // Discard pending link reads as well as the image and excerpts from the old revision.
    linkRequest.current++;
    setPreview(null);
    setLinkRows([]);
    setReviewError(t("brief.review.unavailable"));
  };

  const applyReviewAction = async () => {
    if (!confirmation || reviewing.current || reviewBlocked || confirmation.revision !== revision ||
        confirmation.status !== status) return;
    const { action, feedback, revision: expected } = confirmation;
    const generation = reviewGeneration.current;
    reviewing.current = true;
    setConfirmation(null);
    setReviewBusy(true);
    setReviewError(null);
    try {
      const current = await api.getBrief(project.id, initialBrief.id);
      if (generation !== reviewGeneration.current) return;
      if (current.project_id !== project.id || current.id !== initialBrief.id ||
          current.revision !== expected || current.status !== confirmation.status ||
          current.is_reference || current.archived_at) {
        invalidateReviewTarget();
        return;
      }
      let updated: BriefDocumentView;
      if (action === "submit") {
        updated = await api.submitReview(
          project.id,
          initialBrief.id,
          expected,
          feedback || undefined,
        );
        setReviewNote("");
      } else if (action === "approve") {
        updated = await api.approveBrief(
          project.id,
          initialBrief.id,
          expected,
          feedback || undefined,
        );
        setDecisionFeedback("");
      } else {
        updated = await api.requestChanges(project.id, initialBrief.id, expected, feedback);
        setDecisionFeedback("");
      }
      setRevision(updated.revision);
      setStatus(updated.status);
      setArchived(Boolean(updated.archived_at));
      onSaved(updated);
      const [, revisionPage] = await Promise.all([
        loadReviews(true),
        api.listRevisions(project.id, initialBrief.id),
        refreshLinks(),
      ]);
      setRevisions(revisionPage.items);
    } catch (failure) {
      if (failure instanceof BriefApiError && [401, 403, 404, 409].includes(failure.status ?? 0)) {
        invalidateReviewTarget();
      } else {
        setReviewError(errorMessage(failure, t));
      }
    } finally {
      reviewing.current = false;
      setReviewBusy(false);
    }
  };

  const restoreRevision = async (targetRevision: number) => {
    if (locked) return;
    setError(null);
    try {
      const restored = await api.restoreRevision(
        project.id,
        initialBrief.id,
        targetRevision,
        revision,
      );
      // Our restore committed a revision. Keep edits made while waiting for it.
      const keepEdits = snapshotRef.current !== content;
      applyServerBrief(restored, keepEdits);
      if (!keepEdits) setNotice(t("brief.editor.restoreDone"));
    } catch (failure) {
      if (failure instanceof BriefApiError && failure.isRevisionConflict) {
        setConflict(true);
      } else {
        setError(errorMessage(failure, t));
      }
    }
  };

  const requestBack = () => {
    if (saving) return;
    if (editorPending) setConfirmBack(true);
    else onBack();
  };
  const discardDialog = (
    <ConfirmDialog
      open={confirmBack}
      onOpenChange={setConfirmBack}
      tone="destructive"
      title={t("brief.editor.discardTitle")}
      confirmLabel={t("brief.editor.discard")}
      cancelLabel={t("brief.editor.keepEditing")}
      onConfirm={() => {
        if (dirty) clearDraft();
        onBack();
      }}
    />
  );
  const prompt = recovery.prompt((next) => {
    setContent(next);
    setDirty(true);
    setView(workspaceHasContent(next.workspace) ? "environment" : "classic");
  }, onBack, t("brief.contents"));
  const pendingMarker = updatePending && <span hidden data-update-pending="true" />;
  if (prompt) return <>{pendingMarker}{prompt}</>;
  const editorMessage: EditorProps["t"] = (key, params) =>
    isReference && key === "brief.editor.locked" ? recovery.reference : t(key, params);
  const targetBanner = focusNodeMissing || linkedRevisionChanged ? (
    <div
      role="status"
      data-brief-target-banner={focusNodeMissing ? "node_missing" : "revision_changed"}
      className="flex flex-wrap items-center gap-2 border-b border-warning-border bg-warning-bg px-2.5 py-1.5 text-xs text-warning"
    >
      <span>{focusNodeMissing ? t("brief.target.nodeMissing") :
        t("brief.target.revisionChanged", { linked: linkedRevision!, current: revision })}</span>
      <Button variant="secondary" size="xs" onClick={requestBack} data-brief-return-to-content="true">
        {t("brief.target.returnToContent")}
      </Button>
    </div>
  ) : null;
  if (recheck && resolved?.revision !== revision) return <>{pendingMarker}<p role="status">{t("brief.workspace.loadingBrief")}</p></>;
  if (frameMissing) return <>{pendingMarker}{discardDialog}{targetBanner}</>;
  if (view === "environment" && workspaceHasContent(content.workspace)) {
    return (
      <EnvironmentDrafts.Provider value={environmentDrafts}>
      {pendingMarker}
      {discardDialog}
      {recovery.warning}
      {targetBanner}
      <BriefEnvironment
        initialNodeId={focusNodeId}
        initialScreen={linkedScreen}
        designAction={designAction}
        api={api}
        brief={initialBrief}
        workspace={content.workspace!}
        title={content.title}
        revision={revision}
        status={status}
        dirty={dirty}
        saving={saving}
        locked={locked}
        notice={notice}
        conflict={conflict}
        error={error}
        t={editorMessage}
        onWorkspaceChange={applyWorkspaceChange}
        onSave={() => void saveWorkspace()}
        onReloadLatest={() => void reloadLatest()}
        onBack={requestBack}
        onSwitchToClassic={() => setView("classic")}
      />
      </EnvironmentDrafts.Provider>
    );
  }

  const nodeById = new Map(content.graph.nodes.map((node) => [node.id, node]));
  const dependencyCandidates = selectedNode
    ? content.graph.nodes.filter((candidate) => candidate.id !== selectedNode.id)
    : [];

  return (
    <div
      data-brief-workspace-view="editor"
      data-brief-id={initialBrief.id}
      data-brief-status={status}
      data-update-pending={updatePending}
      data-brief-screen={linkedScreen}
      data-brief-linked-study={linkedStudyId ?? undefined}
      data-brief-linked-variant={linkedVariantId ?? undefined}
      className="flex min-h-0 flex-1 flex-col overflow-hidden"
      onKeyDown={(event) => {
        if (event.key === "Escape" && !convertOpen) {
          setConnectMode(false);
          setConnectSource(null);
          if (document.activeElement === svgRef.current) {
            (document.activeElement as HTMLElement).blur();
          }
        }
      }}
    >
      <div className="flex h-10 shrink-0 flex-wrap items-center gap-1.5 border-b border-subtle bg-toolbar px-2.5">
        {discardDialog}
        <Button variant="ghost" size="xs" disabled={saving} onClick={requestBack}>
          <ArrowLeft className="size-3" aria-hidden="true" />
          {t("brief.contents")}
        </Button>
        {workspaceHasContent(content.workspace) ? (
          <Button
            variant="secondary"
            size="xs"
            onClick={() => setView("environment")}
            data-brief-show-workspace="true"
          >
            {t("brief.env.classicBack")}
          </Button>
        ) : null}
        <input
          aria-label={t("brief.editor.title")}
          value={content.title}
          disabled={locked}
          onChange={(event) => {
            const value = event.target.value;
            applyChange((draft) => {
              draft.title = value;
            });
          }}
          className="h-7 min-w-40 max-w-72 flex-1 rounded-sm border border-default bg-input px-2 text-xs text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
        />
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
        <div className="ml-auto flex items-center gap-1.5">
          <Button
            size="sm"
            onClick={() => void save()}
            disabled={saving || locked || !dirty}
            data-brief-save="true"
          >
            {saving ? t("brief.editor.saving") : t("brief.editor.save")}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void openConvert()}
            disabled={isReference || selectedIds.length === 0 || archived}
            data-brief-convert-open="true"
          >
            {t("brief.editor.convertSelected")}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => void archive()}
            disabled={archived || locked || initialBrief.is_primary}
          >
            {t("brief.editor.archive")}
          </Button>
        </div>
      </div>

      {recovery.warning}
      {locked ? (
        <p
          role="note"
          className="border-b border-warning-border bg-warning-bg px-2.5 py-1.5 text-[11px] text-warning"
        >
          {editorMessage("brief.editor.locked")}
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
          <Button variant="secondary" size="xs" onClick={() => void reloadLatest()}>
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
      {targetBanner}

      <div className="grid min-h-0 flex-1 grid-cols-1 overflow-hidden lg:grid-cols-[minmax(0,1fr)_340px]">
        <div className="flex min-h-0 flex-col overflow-hidden">
          <div className="flex flex-wrap items-center gap-1.5 border-b border-subtle bg-panel px-2 py-1.5">
            <label className="flex items-center gap-1 text-[11px] text-secondary">
              <span>{t("brief.editor.nodeKind")}</span>
              <Select
                aria-label={t("brief.editor.nodeKind")}
                value={addKind}
                onChange={(event) => setAddKind(event.target.value as BriefNodeKind)}
                wrapperClassName="w-32"
              >
                {NODE_KINDS.map((kind) => (
                  <option key={kind} value={kind}>
                    {t(`brief.kind.${kind}` as BriefMessageKey)}
                  </option>
                ))}
              </Select>
            </label>
            <Button
              variant="secondary"
              size="xs"
              onClick={addNode}
              disabled={locked || content.graph.nodes.length >= 200}
              data-brief-add-node="true"
            >
              {t("brief.editor.addNode")}
            </Button>
            <Button
              variant={connectMode ? "primary" : "secondary"}
              size="xs"
              onClick={() => {
                setConnectMode((value) => !value);
                setConnectSource(null);
              }}
              disabled={locked}
              data-brief-connect="true"
            >
              {t("brief.editor.connect")}
            </Button>
            <label className="flex items-center gap-1 text-[11px] text-secondary">
              <span>{t("brief.editor.edgeKind")}</span>
              <Select
                aria-label={t("brief.editor.edgeKind")}
                value={edgeKind}
                onChange={(event) => setEdgeKind(event.target.value as BriefEdgeKind)}
                wrapperClassName="w-28"
              >
                {EDGE_KINDS.map((kind) => (
                  <option key={kind} value={kind}>
                    {t(`brief.edge.${kind}` as BriefMessageKey)}
                  </option>
                ))}
              </Select>
            </label>
            <Button
              variant="secondary"
              size="xs"
              onClick={() => deleteNodes(selectedIds)}
              disabled={locked || selectedIds.length === 0}
            >
              {t("brief.editor.deleteSelected")}
            </Button>
            <span className="mx-1 h-4 w-px bg-border-subtle" aria-hidden="true" />
            <Button variant="ghost" size="xs" onClick={undo} disabled={locked || undoStack.length === 0}>
              {t("brief.editor.undo")}
            </Button>
            <Button variant="ghost" size="xs" onClick={redo} disabled={locked || redoStack.length === 0}>
              {t("brief.editor.redo")}
            </Button>
            <span className="mx-1 h-4 w-px bg-border-subtle" aria-hidden="true" />
            <Button
              variant="ghost"
              size="xs"
              aria-label={t("brief.editor.zoomOut")}
              onClick={() => setZoom((value) => Math.max(0.5, Number((value - 0.1).toFixed(2))))}
            >
              −
            </Button>
            <span className="font-mono text-[11px] text-muted" data-brief-zoom={zoom}>
              {Math.round(zoom * 100)}%
            </span>
            <Button
              variant="ghost"
              size="xs"
              aria-label={t("brief.editor.zoomIn")}
              onClick={() => setZoom((value) => Math.min(2, Number((value + 0.1).toFixed(2))))}
            >
              +
            </Button>
            <Button
              variant="ghost"
              size="xs"
              onClick={() => {
                setZoom(1);
                setPan({ x: 0, y: 0 });
              }}
            >
              {t("brief.editor.fit")}
            </Button>
            <span className="ml-auto text-[11px] text-muted">
              {connectMode
                ? connectSource
                  ? t("brief.editor.connectActive")
                  : t("brief.editor.connectHint")
                : t("brief.editor.selectedCount", { count: selectedIds.length })}
            </span>
          </div>

          <div className="min-h-[220px] flex-1 overflow-hidden bg-canvas p-2">
            <svg
              ref={svgRef}
              role="img"
              aria-label={t("brief.editor.canvasLabel")}
              data-brief-canvas="true"
              data-zoom={zoom}
              data-pan-x={pan.x}
              data-pan-y={pan.y}
              viewBox="0 0 1000 600"
              tabIndex={0}
              className="h-full w-full rounded-sm border border-subtle bg-canvas focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
              onPointerMove={handlePointerMove}
              onPointerUp={handlePointerUp}
              onPointerLeave={handlePointerUp}
              onClick={() => {
                setSelectedIds([]);
              }}
              onKeyDown={handleCanvasKeyDown}
            >
              <g transform={`translate(${pan.x} ${pan.y}) scale(${zoom})`}>
                {content.graph.edges.map((edge) => {
                  const from = nodeById.get(edge.from);
                  const to = nodeById.get(edge.to);
                  if (!from || !to) return null;
                  return (
                    <line
                      key={edge.id}
                      data-edge-id={edge.id}
                      data-edge-kind={edge.kind}
                      x1={from.x * 1000}
                      y1={from.y * 600}
                      x2={to.x * 1000}
                      y2={to.y * 600}
                      style={{
                        stroke:
                          edge.kind === "dependency"
                            ? "var(--atrium-warning)"
                            : "var(--atrium-node-border)",
                      }}
                      strokeWidth={2}
                      strokeDasharray={edge.kind === "dependency" ? "6 4" : undefined}
                    />
                  );
                })}
                {content.graph.nodes.map((node) => {
                  const isSelected = selectedIds.includes(node.id);
                  const isSource = connectSource === node.id;
                  return (
                    <g
                      key={node.id}
                      data-node-id={node.id}
                      data-node-kind={node.kind}
                      data-node-title={node.title}
                      data-selected={isSelected ? "true" : "false"}
                      data-node-x={node.x.toFixed(4)}
                      data-node-y={node.y.toFixed(4)}
                      role="button"
                      tabIndex={0}
                      aria-label={t("brief.editor.nodeLabel", {
                        title: node.title,
                        kind: t(`brief.kind.${node.kind}` as BriefMessageKey),
                      })}
                      aria-pressed={isSelected}
                      className="cursor-pointer outline-none focus-visible:outline-none"
                      onClick={(event) => handleNodeClick(node.id, event)}
                      onPointerDown={(event) => handlePointerDown(event, node)}
                      onKeyDown={(event) => handleNodeKeyDown(event, node)}
                    >
                      <rect
                        x={node.x * 1000 - 70}
                        y={node.y * 600 - 24}
                        width={140}
                        height={48}
                        rx={8}
                        style={{
                          fill: "var(--atrium-node-bg)",
                          stroke: isSource
                            ? "var(--atrium-info)"
                            : isSelected
                              ? "var(--atrium-node-selected)"
                              : "var(--atrium-node-border)",
                        }}
                        strokeWidth={isSelected || isSource ? 3 : 1.5}
                      />
                      <text
                        x={node.x * 1000}
                        y={node.y * 600 + 4}
                        textAnchor="middle"
                        style={{ fill: "var(--atrium-node-text)" }}
                        fontSize={12}
                      >
                        {node.title.length > 22 ? `${node.title.slice(0, 21)}…` : node.title}
                      </text>
                    </g>
                  );
                })}
              </g>
            </svg>
          </div>

          <div className="border-t border-subtle bg-panel p-2">
            <label className="block space-y-1 text-[11px] text-secondary">
              <span>{t("brief.editor.description")}</span>
              <Textarea
                aria-label={t("brief.editor.description")}
                rows={3}
                value={content.description}
                disabled={locked}
                onChange={(event) => {
                  const value = event.target.value;
                  applyChange((draft) => {
                    draft.description = value;
                  });
                }}
              />
            </label>
            <div className="mt-2 rounded-sm border border-subtle bg-panel-raised p-2">
              <p className="mb-1 text-[10px] font-semibold uppercase tracking-wide text-muted">
                {t("brief.editor.preview")}
              </p>
              <MarkdownPreview text={content.description} />
            </div>
          </div>
        </div>

        <aside className="flex min-h-0 flex-col overflow-auto border-l border-subtle bg-panel">
          <section className="border-b border-subtle p-2.5" aria-label={t("brief.editor.inspectorTitle")}>
            <h2 className="mb-2 text-xs font-semibold text-primary">
              {t("brief.editor.inspectorTitle")}
            </h2>
            {!selectedNode ? (
              <p className="text-[11px] text-secondary">{t("brief.editor.noSelection")}</p>
            ) : (
              <div className="space-y-2">
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.editor.nodeTitle")}</span>
                  <Input
                    aria-label={t("brief.editor.nodeTitle")}
                    value={selectedNode.title}
                    disabled={locked}
                    onChange={(event) => {
                      const value = event.target.value;
                      updateNode(selectedNode.id, (node) => {
                        node.title = value;
                      });
                    }}
                  />
                </label>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.editor.nodeKind")}</span>
                  <Select
                    aria-label={`${t("brief.editor.nodeKind")} inspector`}
                    value={selectedNode.kind}
                    disabled={locked}
                    onChange={(event) => {
                      const kind = event.target.value as BriefNodeKind;
                      updateNode(selectedNode.id, (node) => {
                        node.kind = kind;
                        if (kind !== "sketch") delete node.sketch_id;
                      });
                    }}
                  >
                    {NODE_KINDS.map((kind) => (
                      <option key={kind} value={kind}>
                        {t(`brief.kind.${kind}` as BriefMessageKey)}
                      </option>
                    ))}
                  </Select>
                </label>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.editor.nodeText")}</span>
                  <Textarea
                    aria-label={t("brief.editor.nodeText")}
                    rows={3}
                    value={selectedNode.text}
                    disabled={locked}
                    onChange={(event) => {
                      const value = event.target.value;
                      updateNode(selectedNode.id, (node) => {
                        node.text = value;
                      });
                    }}
                  />
                </label>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.editor.acceptance")}</span>
                  <Textarea
                    aria-label={t("brief.editor.acceptance")}
                    rows={2}
                    value={selectedNode.acceptance_criteria.join("\n")}
                    disabled={locked}
                    onChange={(event) => {
                      const value = event.target.value;
                      updateNode(selectedNode.id, (node) => {
                        node.acceptance_criteria = splitLines(value);
                      });
                    }}
                  />
                </label>
                <div
                  className="space-y-1 text-[11px] text-secondary"
                  data-brief-dependencies="true"
                >
                  <span className="block">{t("brief.editor.dependencies")}</span>
                  {selectedNode.dependencies.length === 0 ? (
                    <p className="text-[10px] text-muted" data-no-dependencies="true">
                      {t("brief.editor.noDependencies")}
                    </p>
                  ) : (
                    <ul role="list" className="space-y-1">
                      {selectedNode.dependencies.map((dependencyId) => {
                        const dependencyNode = nodeById.get(dependencyId);
                        return (
                          <li
                            key={dependencyId}
                            data-dependency-id={dependencyId}
                            data-dependency-missing={dependencyNode ? "false" : "true"}
                            className="flex items-center gap-1 rounded-sm border border-subtle bg-panel-raised px-1.5 py-1"
                          >
                            <div className="min-w-0 flex-1">
                              {dependencyNode ? (
                                <p className="truncate font-medium text-primary">
                                  {dependencyNode.title}
                                </p>
                              ) : null}
                              <p className="truncate font-mono text-[10px] text-muted">
                                {dependencyId}
                                {!dependencyNode ? (
                                  <span
                                    data-missing-dependency="true"
                                    className="ml-1 font-sans text-warning"
                                  >
                                    · {t("brief.editor.dependencyMissing")}
                                  </span>
                                ) : null}
                              </p>
                            </div>
                            <Button
                              variant="ghost"
                              size="xs"
                              disabled={locked}
                              aria-label={`${t("brief.editor.removeDependency")}: ${dependencyId}`}
                              data-remove-dependency={dependencyId}
                              onClick={() => removeDependency(selectedNode.id, dependencyId)}
                            >
                              ×
                            </Button>
                          </li>
                        );
                      })}
                    </ul>
                  )}
                  <label className="block space-y-1">
                    <span>{t("brief.editor.addDependency")}</span>
                    <Select
                      aria-label={t("brief.editor.addDependency")}
                      value=""
                      disabled={locked || dependencyCandidates.length === 0}
                      data-add-dependency="true"
                      onChange={(event) => {
                        const value = event.target.value;
                        if (value) addDependency(selectedNode.id, value);
                      }}
                    >
                      <option value="">{t("brief.editor.addDependencyPlaceholder")}</option>
                      {dependencyCandidates.map((candidate) => (
                        <option key={candidate.id} value={candidate.id}>
                          {`${candidate.title} (${candidate.id})`}
                        </option>
                      ))}
                    </Select>
                  </label>
                </div>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.editor.parent")}</span>
                  <Select
                    aria-label={t("brief.editor.parent")}
                    value={selectedNode.parent_node_id ?? ""}
                    disabled={locked}
                    onChange={(event) => {
                      const value = event.target.value;
                      updateNode(selectedNode.id, (node) => {
                        if (value) node.parent_node_id = value;
                        else delete node.parent_node_id;
                      });
                    }}
                  >
                    <option value="">{t("brief.editor.none")}</option>
                    {content.graph.nodes
                      .filter(
                        (candidate) =>
                          candidate.id !== selectedNode.id &&
                          (candidate.kind === "goal" || candidate.kind === "task"),
                      )
                      .map((candidate) => (
                        <option key={candidate.id} value={candidate.id}>
                          {candidate.title}
                        </option>
                      ))}
                  </Select>
                </label>
                {designAction(selectedNode.id, "brief_editor", selectedNode.sketch_id)}

                <Button
                  variant="danger"
                  size="xs"
                  onClick={() => deleteNodes([selectedNode.id])}
                  disabled={locked}
                >
                  {t("brief.editor.removeNode")}
                </Button>

                {selectedNode.kind === "sketch" ? (
                  <div
                    data-brief-sketch-editor="true"
                    className="mt-2 space-y-2 rounded-sm border border-subtle bg-panel-raised p-2"
                  >
                    <h3 className="text-[11px] font-semibold text-primary">
                      {t("brief.editor.sketchTitle")}
                    </h3>
                    {!sketchOf(selectedNode) ? (
                      <Button
                        variant="secondary"
                        size="xs"
                        disabled={locked}
                        onClick={() => {
                          const sketchId = uniqueId(
                            "sketch",
                            content.sketches.map((sketch) => sketch.id),
                          );
                          applyChange((draft) => {
                            draft.sketches.push({
                              id: sketchId,
                              title: t("brief.editor.sketchTitle"),
                              canvas_width: 640,
                              canvas_height: 480,
                              shapes: [],
                            });
                            const node = draft.graph.nodes.find(
                              (candidate) => candidate.id === selectedNode.id,
                            );
                            if (node) node.sketch_id = sketchId;
                          });
                        }}
                      >
                        {t("brief.editor.addShape")}
                      </Button>
                    ) : (
                      (() => {
                        const sketch = sketchOf(selectedNode)!;
                        return (
                          <>
                            <Input
                              aria-label={t("brief.editor.sketchTitle")}
                              value={sketch.title}
                              disabled={locked}
                              onChange={(event) => {
                                const value = event.target.value;
                                updateSketch(sketch.id, (draftSketch) => {
                                  draftSketch.title = value;
                                });
                              }}
                            />
                            <svg
                              role="img"
                              aria-label={t("brief.editor.sketchCanvas")}
                              data-brief-sketch="true"
                              viewBox="0 0 320 200"
                              className="h-32 w-full rounded-sm border border-subtle bg-canvas"
                            >
                              {sketch.shapes.map((shape) => {
                                const x = clamp01(shape.x) * 320;
                                const y = clamp01(shape.y) * 200;
                                const width = clamp01(shape.width) * 320;
                                const height = clamp01(shape.height) * 200;
                                const stroke = "var(--atrium-annotation-teal)";
                                if (shape.kind === "rectangle" || shape.kind === "ellipse") {
                                  return (
                                    <g key={shape.id} data-shape-id={shape.id} data-shape-kind={shape.kind}>
                                      {shape.kind === "rectangle" ? (
                                        <rect
                                          x={x}
                                          y={y}
                                          width={width}
                                          height={height}
                                          fill="none"
                                          style={{ stroke }}
                                          strokeWidth={2}
                                        />
                                      ) : (
                                        <ellipse
                                          cx={x + width / 2}
                                          cy={y + height / 2}
                                          rx={width / 2}
                                          ry={height / 2}
                                          fill="none"
                                          style={{ stroke }}
                                          strokeWidth={2}
                                        />
                                      )}
                                      {shape.label ? (
                                        <text
                                          x={x + 4}
                                          y={y + 14}
                                          style={{ fill: "var(--atrium-node-text)" }}
                                          fontSize={10}
                                        >
                                          {shape.label}
                                        </text>
                                      ) : null}
                                    </g>
                                  );
                                }
                                if (shape.kind === "line" || shape.kind === "arrow") {
                                  const toX = clamp01(shape.to_x ?? shape.x) * 320;
                                  const toY = clamp01(shape.to_y ?? shape.y) * 200;
                                  return (
                                    <g key={shape.id} data-shape-id={shape.id} data-shape-kind={shape.kind}>
                                      <line
                                        x1={x}
                                        y1={y}
                                        x2={toX}
                                        y2={toY}
                                        style={{ stroke }}
                                        strokeWidth={2}
                                        markerEnd={shape.kind === "arrow" ? "url(#brief-arrow)" : undefined}
                                      />
                                    </g>
                                  );
                                }
                                return (
                                  <text
                                    key={shape.id}
                                    data-shape-id={shape.id}
                                    data-shape-kind={shape.kind}
                                    x={x}
                                    y={y + 12}
                                    style={{ fill: "var(--atrium-node-text)" }}
                                    fontSize={11}
                                  >
                                    {shape.label}
                                  </text>
                                );
                              })}
                              <defs>
                                <marker
                                  id="brief-arrow"
                                  markerWidth="6"
                                  markerHeight="6"
                                  refX="5"
                                  refY="3"
                                  orient="auto"
                                >
                                  <path
                                    d="M0,0 L6,3 L0,6 z"
                                    style={{ fill: "var(--atrium-annotation-teal)" }}
                                  />
                                </marker>
                              </defs>
                            </svg>
                            <div className="flex flex-wrap gap-1">
                              {SHAPE_KINDS.map((shapeKind) => (
                                <Button
                                  key={shapeKind}
                                  variant="secondary"
                                  size="xs"
                                  disabled={locked || sketch.shapes.length >= 200}
                                  onClick={() => addShape(sketch, shapeKind)}
                                >
                                  + {t(`brief.shape.${shapeKind}` as BriefMessageKey)}
                                </Button>
                              ))}
                            </div>
                            <ul role="list" className="space-y-1">
                              {sketch.shapes.map((shape) => {
                                const geometryFields: Array<{
                                  field: ShapeGeometryField;
                                  labelKey: BriefMessageKey;
                                  value: number;
                                }> = [
                                  {
                                    field: "x",
                                    labelKey: "brief.editor.shapeX",
                                    value: shape.x,
                                  },
                                  {
                                    field: "y",
                                    labelKey: "brief.editor.shapeY",
                                    value: shape.y,
                                  },
                                  {
                                    field: "width",
                                    labelKey: "brief.editor.shapeWidth",
                                    value: shape.width,
                                  },
                                  {
                                    field: "height",
                                    labelKey: "brief.editor.shapeHeight",
                                    value: shape.height,
                                  },
                                ];
                                if (shape.kind === "line" || shape.kind === "arrow") {
                                  geometryFields.push(
                                    {
                                      field: "to_x",
                                      labelKey: "brief.editor.shapeToX",
                                      value: shape.to_x ?? shape.x,
                                    },
                                    {
                                      field: "to_y",
                                      labelKey: "brief.editor.shapeToY",
                                      value: shape.to_y ?? shape.y,
                                    },
                                  );
                                }
                                return (
                                  <li
                                    key={shape.id}
                                    data-shape-row={shape.id}
                                    className="space-y-1 rounded-sm border border-subtle bg-panel p-1"
                                  >
                                    <div className="flex items-center gap-1">
                                      <Input
                                        aria-label={`${t("brief.editor.shapeLabel")} ${shape.id}`}
                                        value={shape.label}
                                        disabled={locked}
                                        onChange={(event) => {
                                          const value = event.target.value;
                                          updateSketch(sketch.id, (draftSketch) => {
                                            const target = draftSketch.shapes.find(
                                              (candidate) => candidate.id === shape.id,
                                            );
                                            if (target) target.label = value;
                                          });
                                        }}
                                      />
                                      <Button
                                        variant="ghost"
                                        size="xs"
                                        disabled={locked}
                                        aria-label={`${t("brief.editor.removeShape")} ${shape.id}`}
                                        onClick={() => {
                                          updateSketch(sketch.id, (draftSketch) => {
                                            draftSketch.shapes = draftSketch.shapes.filter(
                                              (candidate) => candidate.id !== shape.id,
                                            );
                                          });
                                        }}
                                      >
                                        ×
                                      </Button>
                                    </div>
                                    <div className="flex flex-wrap items-center gap-1">
                                      <span className="font-mono text-[10px] text-muted">
                                        {shape.id} ·{" "}
                                        {t(`brief.shape.${shape.kind}` as BriefMessageKey)}
                                      </span>
                                      {geometryFields.map(({ field, labelKey, value }) => (
                                        <span
                                          key={field}
                                          className="flex items-center gap-0.5 text-[10px] text-muted"
                                        >
                                          <span aria-hidden="true">{t(labelKey)}</span>
                                          <ShapeNumberInput
                                            ariaLabel={`${t(labelKey)} ${shape.id}`}
                                            field={field}
                                            shapeId={shape.id}
                                            value={value}
                                            disabled={locked}
                                            onChange={(next) =>
                                              updateShapeGeometry(sketch.id, shape.id, field, next)
                                            }
                                          />
                                        </span>
                                      ))}
                                    </div>
                                  </li>
                                );
                              })}
                            </ul>
                          </>
                        );
                      })()
                    )}
                  </div>
                ) : null}
              </div>
            )}
          </section>

          <section className="border-b border-subtle p-2.5" aria-label={t("brief.links.title")}>
            <h2 className="mb-1 text-xs font-semibold text-primary">{t("brief.links.title")}</h2>
            <p
              role="note"
              className="mb-2 rounded-sm border border-info-border bg-info-bg px-2 py-1 text-[10px] leading-snug text-info"
            >
              {t("brief.links.knowledgeNote")}
            </p>
            {links.length === 0 ? (
              <p className="mb-2 text-[11px] text-secondary">{t("brief.links.empty")}</p>
            ) : (
              <ul role="list" className="mb-2 space-y-1.5">
                {links.map((link) => (
                  <li
                    key={link.id}
                    data-brief-link={link.id}
                    data-link-kind={link.kind}
                    data-broken={link.broken ? "true" : "false"}
                    className="rounded-sm border border-subtle bg-panel-raised p-1.5"
                  >
                    <div className="flex flex-wrap items-center gap-1">
                      <Badge variant="outline">
                        {t(`brief.links.kind.${link.kind}` as BriefMessageKey)}
                      </Badge>
                      {!link.broken && link.target_status ? (
                        <span
                          data-knowledge-status={link.target_status}
                          className={cn(
                            "inline-flex h-5 items-center rounded-full border px-1.5 text-[10px] font-medium",
                            link.target_status === "active" &&
                              "border-success-border bg-success-bg text-success",
                            link.target_status === "proposed" &&
                              "border-warning-border bg-warning-bg text-warning",
                            link.target_status === "rejected" &&
                              "border-danger-border bg-danger-bg text-danger",
                            link.target_status === "superseded" &&
                              "border-default bg-panel text-muted",
                          )}
                        >
                          {t(`brief.links.knowledge.${link.target_status}` as BriefMessageKey)}
                        </span>
                      ) : null}
                      {link.broken ? (
                        <span
                          data-broken-indicator="true"
                          className="inline-flex h-5 items-center rounded-full border border-danger-border bg-danger-bg px-1.5 text-[10px] font-medium text-danger"
                        >
                          {t("brief.links.broken")}
                        </span>
                      ) : null}
                      {!linksLocked ? (
                        <Button
                          variant="ghost"
                          size="xs"
                          className="ml-auto"
                          disabled={linkBusy}
                          aria-label={`${t("brief.links.remove")}: ${link.broken ? link.target_id : link.target_title ?? link.target_id}`}
                          onClick={() => void removeLink(link.id)}
                        >
                          ×
                        </Button>
                      ) : null}
                    </div>
                    {!link.broken ? (
                      <>
                        <p className="mt-1 truncate text-[11px] font-medium text-primary">
                          {link.target_title ?? link.target_id}
                        </p>
                        {link.target_excerpt ? (
                          <p className="break-words text-[10px] leading-snug text-secondary">
                            {link.target_excerpt}
                          </p>
                        ) : null}
                        {api.getLinkPreview && !archived && !linkedRevisionChanged &&
                          (link.kind === "capture" || link.kind === "round") && (
                          <VisualPreview projectId={project.id} link={link} load={api.getLinkPreview}
                            open={preview === link} toggle={() => setPreview(preview === link ? null : link)}
                            refresh={checkFallback} t={t} />
                        )}
                      </>
                    ) : (
                      <p className="mt-1 font-mono text-[10px] text-muted">{link.target_id}</p>
                    )}
                  </li>
                ))}
              </ul>
            )}
            {!linksLocked ? (
              <div className="space-y-1.5">
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.links.kind")}</span>
                  <Select
                    aria-label={t("brief.links.kind")}
                    disabled={linkBusy}
                    value={linkKind}
                    onChange={(event) => setLinkKind(event.target.value as BriefLinkKindView)}
                  >
                    {(["knowledge_document", "capture", "round"] as const).map((kind) => (
                      <option key={kind} value={kind}>
                        {t(`brief.links.kind.${kind}` as BriefMessageKey)}
                      </option>
                    ))}
                  </Select>
                </label>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.links.targetId")}</span>
                  <Input
                    aria-label={t("brief.links.targetId")}
                    disabled={linkBusy}
                    value={linkTarget}
                    onChange={(event) => setLinkTarget(event.target.value)}
                  />
                </label>
                <Button
                  variant="secondary"
                  size="xs"
                  disabled={linkBusy || linkTarget.trim().length === 0}
                  onClick={() => void addLink()}
                >
                  {linkBusy ? t("brief.links.adding") : t("brief.links.add")}
                </Button>
              </div>
            ) : null}
            {panelError ? (
              <p role="alert" className="mt-1.5 text-[11px] text-danger">
                {panelError}
              </p>
            ) : null}
          </section>

          <section className="border-b border-subtle p-2.5" aria-label={t("brief.review.title")}>
            <h2 ref={reviewHeading} tabIndex={-1} className="mb-1 text-xs font-semibold text-primary">{t("brief.review.title")}</h2>
            {confirmation && (
              <Dialog open onOpenChange={open => { if (!open) setConfirmation(null); }}>
                <DialogContent
                  showCloseButton={false}
                  className="max-h-[85vh] overflow-auto break-words"
                  onCloseAutoFocus={event => {
                    event.preventDefault();
                    const trigger = confirmation.trigger;
                    if (trigger.isConnected && !trigger.disabled) trigger.focus();
                    else reviewHeading.current?.focus();
                  }}
                >
                  <DialogHeader>
                    <DialogTitle>{t(`brief.review.${confirmation.action}`)}</DialogTitle>
                    <DialogDescription>
                      <span className="mb-2 block font-semibold text-primary">
                        {t("brief.review.target", { title: confirmation.title, revision: confirmation.revision })}
                      </span>
                      {t(`brief.review.confirm.${confirmation.action}`)} {t("brief.review.record")}
                    </DialogDescription>
                  </DialogHeader>
                  {confirmation.feedback && (
                    <blockquote className="whitespace-pre-wrap rounded-sm border border-subtle bg-panel-raised p-2 text-sm text-secondary">
                      {confirmation.feedback}
                    </blockquote>
                  )}
                  <DialogFooter className="flex-wrap">
                    <Button variant="secondary" onClick={() => setConfirmation(null)}>{t("brief.convert.cancel")}</Button>
                    <Button disabled={reviewBlocked || reviewBusy} onClick={() => void applyReviewAction()}>
                      {t(`brief.review.${confirmation.action}`)}
                    </Button>
                  </DialogFooter>
                </DialogContent>
              </Dialog>
            )}
            <p className="mb-2 text-[10px] text-muted">{t("brief.review.humanOnly")}</p>
            {status === "draft" || status === "changes_requested" ? (
              <div className="space-y-1.5">
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.review.submitNote")}</span>
                  <Textarea
                    aria-label={t("brief.review.submitNote")}
                    disabled={reviewReadOnly || reviewBusy}
                    rows={2}
                    value={reviewNote}
                    onChange={(event) => setReviewNote(event.target.value)}
                  />
                </label>
                <Button
                  variant="secondary"
                  size="xs"
                  disabled={reviewBlocked || reviewBusy}
                  onClick={event => prepareReview("submit", event.currentTarget)}
                >
                  {t("brief.review.submit")}
                </Button>
              </div>
            ) : null}
            {status === "in_review" ? (
              <div className="space-y-1.5">
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.review.feedback")}</span>
                  <Textarea
                    aria-label={t("brief.review.feedback")}
                    disabled={reviewReadOnly || reviewBusy}
                    rows={2}
                    value={decisionFeedback}
                    onChange={(event) => setDecisionFeedback(event.target.value)}
                  />
                </label>
                <div className="flex flex-wrap gap-1.5">
                  <Button
                    size="xs"
                    disabled={reviewBlocked || reviewBusy}
                    onClick={event => prepareReview("approve", event.currentTarget)}
                  >
                    {t("brief.review.approve")}
                  </Button>
                  <Button
                    variant="secondary"
                    size="xs"
                    disabled={reviewBlocked || reviewBusy}
                    onClick={event => prepareReview("requestChanges", event.currentTarget)}
                  >
                    {t("brief.review.requestChanges")}
                  </Button>
                </div>
              </div>
            ) : null}
            {reviewError ? (
              <p role="alert" className="mt-1.5 text-[11px] text-danger">
                {reviewError}
              </p>
            ) : null}
            <h3 className="mt-2 text-[11px] font-semibold text-secondary">
              {t("brief.review.history")}
            </h3>
            {reviews.length === 0 ? (
              <p className="text-[11px] text-secondary">{t("brief.review.empty")}</p>
            ) : (
              <ul role="list" className="mt-1 space-y-1">
                {reviews.map((review) => (
                  <li
                    key={review.id}
                    data-review-action={review.action}
                    className="rounded-sm border border-subtle bg-panel-raised px-1.5 py-1 text-[10px]"
                  >
                    <span className="font-medium text-primary">
                      {t(`brief.review.action.${review.action}` as BriefMessageKey)}
                    </span>{" "}
                    <span className="text-muted">
                      rev {review.revision} · {review.created_at}
                    </span>
                    {review.feedback ? (
                      <p className="mt-0.5 text-secondary">{review.feedback}</p>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
          </section>

          <section className="p-2.5" aria-label={t("brief.editor.history")}>
            <h2 className="mb-1 text-xs font-semibold text-primary">{t("brief.editor.history")}</h2>
            {revisionsLoading ? (
              <p className="text-[11px] text-secondary">{t("brief.editor.loadingRevisions")}</p>
            ) : revisions.length === 0 ? (
              <p className="text-[11px] text-secondary">{t("brief.editor.revisionsEmpty")}</p>
            ) : (
              <ul role="list" className="space-y-1">
                {revisions.map((item) => (
                  <li
                    key={item.revision}
                    data-revision-row={item.revision}
                    className="flex items-center gap-1 rounded-sm border border-subtle bg-panel-raised px-1.5 py-1 text-[11px]"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate font-medium text-primary">
                        rev {item.revision} · {t(`brief.status.${item.status}` as BriefMessageKey)}
                      </p>
                      <p className="truncate text-[10px] text-muted">
                        {item.content.title}
                      </p>
                    </div>
                    <Button
                      variant="ghost"
                      size="xs"
                      disabled={locked || item.revision === revision}
                      onClick={() => void restoreRevision(item.revision)}
                    >
                      {t("brief.editor.restore")}
                    </Button>
                  </li>
                ))}
              </ul>
            )}
            {nextRevision && !revisionsLoading && <Button size="xs" onClick={() => void loadRevisions(nextRevision)}>
              {t("brief.journey.more")}
            </Button>}
          </section>
        </aside>
      </div>

      <Dialog open={convertOpen} onOpenChange={setConvertOpen}>
        <DialogContent data-brief-convert-dialog="true" className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>{t("brief.convert.title")}</DialogTitle>
            <DialogDescription>{t("brief.convert.description")}</DialogDescription>
          </DialogHeader>
          {convertLoading ? (
            <p className="text-xs text-secondary">{t("brief.convert.loading")}</p>
          ) : commitResult ? (
            <div className="space-y-2" data-convert-result="true">
              <h3 className="text-xs font-semibold text-primary">
                {t("brief.convert.resultTitle")}
              </h3>
              {commitResult.replayed ? (
                <p className="text-[11px] text-muted">{t("brief.convert.replayed")}</p>
              ) : null}
              <ul role="list" className="space-y-1">
                {commitResult.tasks.map((task) => (
                  <li
                    key={task.id}
                    data-converted-task={task.id}
                    className="flex items-center gap-2 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-xs font-medium text-primary">{task.title}</p>
                      <p className="text-[11px] text-muted">
                        {task.status} · {task.kind}
                      </p>
                    </div>
                    <Button
                      variant="secondary"
                      size="xs"
                      onClick={() => onOpenTask?.(task.id)}
                    >
                      {t("brief.convert.openInHub")}
                    </Button>
                  </li>
                ))}
              </ul>
            </div>
          ) : (
            <fieldset className="min-w-0 max-h-96 space-y-2 overflow-auto" disabled={committing}
              onChange={() => setConversionEdited(true)}>
              {convertError ? (
                <p role="alert" className="text-[11px] text-danger">
                  {convertError}
                </p>
              ) : null}
              {drafts.map((draft, index) => (
                <div
                  key={draft.node_id}
                  data-convert-draft={draft.node_id}
                  className="space-y-1.5 rounded-sm border border-subtle bg-panel-raised p-2"
                >
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.convert.draftTitle")}</span>
                    <Input
                      aria-label={`${t("brief.convert.draftTitle")} ${draft.node_id}`}
                      value={draft.title}
                      onChange={(event) => {
                        const value = event.target.value;
                        setDrafts((current) =>
                          current.map((item, itemIndex) =>
                            itemIndex === index ? { ...item, title: value } : item,
                          ),
                        );
                      }}
                    />
                  </label>
                  <div className="grid grid-cols-3 gap-1.5">
                    <label className="block space-y-1 text-[11px] text-secondary">
                      <span>{t("brief.convert.draftKind")}</span>
                      <Select
                        aria-label={`${t("brief.convert.draftKind")} ${draft.node_id}`}
                        value={draft.kind}
                        onChange={(event) => {
                          const value = event.target.value as ConversionDraftView["kind"];
                          setDrafts((current) =>
                            current.map((item, itemIndex) =>
                              itemIndex === index ? { ...item, kind: value } : item,
                            ),
                          );
                        }}
                      >
                        {TASK_KINDS.map((kind) => (
                          <option key={kind} value={kind}>
                            {t(`brief.convert.taskKind.${kind}` as BriefMessageKey)}
                          </option>
                        ))}
                      </Select>
                    </label>
                    <label className="block space-y-1 text-[11px] text-secondary">
                      <span>{t("brief.convert.draftPriority")}</span>
                      <Input
                        aria-label={`${t("brief.convert.draftPriority")} ${draft.node_id}`}
                        type="number"
                        value={draft.priority}
                        onChange={(event) => {
                          const value = Number(event.target.value);
                          setDrafts((current) =>
                            current.map((item, itemIndex) =>
                              itemIndex === index
                                ? { ...item, priority: Number.isFinite(value) ? value : 0 }
                                : item,
                            ),
                          );
                        }}
                      />
                    </label>
                    <label className="block space-y-1 text-[11px] text-secondary">
                      <span>{t("brief.convert.draftRole")}</span>
                      <Input
                        aria-label={`${t("brief.convert.draftRole")} ${draft.node_id}`}
                        value={draft.role_key ?? ""}
                        onChange={(event) => {
                          const value = event.target.value;
                          setDrafts((current) =>
                            current.map((item, itemIndex) =>
                              itemIndex === index
                                ? { ...item, role_key: value || undefined }
                                : item,
                            ),
                          );
                        }}
                      />
                    </label>
                  </div>
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.convert.draftDescription")}</span>
                    <Textarea
                      aria-label={`${t("brief.convert.draftDescription")} ${draft.node_id}`}
                      rows={2}
                      value={draft.description}
                      onChange={(event) => {
                        const value = event.target.value;
                        setDrafts((current) =>
                          current.map((item, itemIndex) =>
                            itemIndex === index ? { ...item, description: value } : item,
                          ),
                        );
                      }}
                    />
                  </label>
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.convert.draftAcceptance")}</span>
                    <Textarea
                      aria-label={`${t("brief.convert.draftAcceptance")} ${draft.node_id}`}
                      rows={2}
                      value={draft.acceptance_criteria.join("\n")}
                      onChange={(event) => {
                        const value = splitLines(event.target.value);
                        setDrafts((current) =>
                          current.map((item, itemIndex) =>
                            itemIndex === index ? { ...item, acceptance_criteria: value } : item,
                          ),
                        );
                      }}
                    />
                  </label>
                  <div className="grid grid-cols-2 gap-1.5">
                    <label className="block space-y-1 text-[11px] text-secondary">
                      <span>{t("brief.convert.draftDependencies")}</span>
                      <Input
                        aria-label={`${t("brief.convert.draftDependencies")} ${draft.node_id}`}
                        value={draft.dependency_node_ids.join(", ")}
                        onChange={(event) => {
                          const value = splitIds(event.target.value);
                          setDrafts((current) =>
                            current.map((item, itemIndex) =>
                              itemIndex === index ? { ...item, dependency_node_ids: value } : item,
                            ),
                          );
                        }}
                      />
                    </label>
                    <label className="block space-y-1 text-[11px] text-secondary">
                      <span>{t("brief.convert.draftParent")}</span>
                      <Input
                        aria-label={`${t("brief.convert.draftParent")} ${draft.node_id}`}
                        value={draft.parent_node_id ?? ""}
                        onChange={(event) => {
                          const value = event.target.value || undefined;
                          setDrafts((current) =>
                            current.map((item, itemIndex) =>
                              itemIndex === index ? { ...item, parent_node_id: value } : item,
                            ),
                          );
                        }}
                      />
                    </label>
                  </div>
                  <label className="flex items-center gap-1.5 text-[11px] text-secondary">
                    <input
                      type="checkbox"
                      checked={draft.is_goal}
                      onChange={(event) => {
                        const checked = event.target.checked;
                        setDrafts((current) =>
                          current.map((item, itemIndex) =>
                            itemIndex === index ? { ...item, is_goal: checked } : item,
                          ),
                        );
                      }}
                    />
                    <span>{t("brief.convert.draftGoal")}</span>
                  </label>
                </div>
              ))}
              {convertError ? null : drafts.length === 0 && !convertLoading ? (
                <p className="text-xs text-secondary">{t("brief.convert.error")}</p>
              ) : null}
            </fieldset>
          )}
          <DialogFooter>
            {commitResult ? (
              <Button variant="secondary" size="sm" onClick={() => setConvertOpen(false)}>
                {t("brief.convert.close")}
              </Button>
            ) : (
              <>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => setConvertOpen(false)}
                  disabled={committing}
                >
                  {t("brief.convert.cancel")}
                </Button>
                <Button
                  size="sm"
                  onClick={() => void commitConversion()}
                  disabled={committing || convertLoading || drafts.length === 0}
                  data-brief-convert-commit="true"
                >
                  {committing ? t("brief.convert.committing") : t("brief.convert.confirm")}
                </Button>
              </>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}

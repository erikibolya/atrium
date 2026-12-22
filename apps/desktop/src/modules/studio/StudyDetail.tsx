import * as React from "react";
import {
  ArrowLeft,
  ExternalLink,
  PanelRightClose,
  PanelRightOpen,
  RefreshCw,
  ShieldAlert,
} from "lucide-react";
import {
  Badge,
  Button,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  cn,
} from "@atrium/ui";
import { BriefPanel, DEFAULT_RENDER_VIEWPORTS, type RenderViewportId } from "./BriefPanel";
import { CommentsPanel } from "./CommentsPanel";
import { DecisionPanel } from "./DecisionPanel";
import { isNetworkError, isRevokedError, localizedError } from "./errors";
import { studyStateBadge } from "./helpers";
import { useStudioI18n } from "./i18n";
import type { StudioMessageKey, StudioTranslateParams } from "./catalog";
import type { StudioPermissions } from "./permissions";
import { RenderPanel } from "./RenderPanel";
import type {
  CreateDesignCommentRequest,
  CreateDesignDecisionRequest,
  CreateDesignHandoffRequest,
  CreateDesignHandoffResponse,
  DesignCommentView,
  DesignDecisionDetailView,
  DesignDecisionResponse,
  DesignRenderJobView,
  DesignRoundView,
  DesignStudyDetailView,
  DesignVariantDetailView,
  RequestDesignRenderResponse,
  StudioApi,
  StudioLocale,
  StudioProjectView,
  StudioRebuildResponse,
  StudioVisualProofComponent,
  StudioVisualProofContext,
} from "./types";
import { VariantStage } from "./VariantStage";
import { VisualProofPanel } from "./VisualProofPanel";
import type { StudioModuleProps } from "./StudioModule";

export type StudyTab = "brief" | "render" | "comments" | "decision" | "proof";

export interface StudyDetailProps {
  api: StudioApi;
  project: StudioProjectView;
  studyId: string;
  permissions: StudioPermissions;
  locale: StudioLocale;
  onBack: () => void;
  briefSource?: StudioModuleProps["briefSource"];
  onOpenBrief?: StudioModuleProps["onOpenBrief"];
  onOpenTask?: (taskId: string, projectId?: string) => void;
  visualProofCompare?: StudioVisualProofComponent;
  visualProofSlot?: React.ReactNode | ((ctx: StudioVisualProofContext) => React.ReactNode);
  pollIntervalMs?: number;
  onHandoffCreated?: (response: CreateDesignHandoffResponse) => void;
  onStudyUpdated?: (study: DesignStudyDetailView) => void;
}

interface Notice {
  key: StudioMessageKey;
  params?: StudioTranslateParams;
}

export function StudyDetail({
  api,
  project,
  studyId,
  permissions,
  locale,
  onBack,
  briefSource,
  onOpenBrief,
  onOpenTask,
  visualProofCompare,
  visualProofSlot,
  pollIntervalMs = 0,
  onHandoffCreated,
  onStudyUpdated,
}: StudyDetailProps) {
  const i18n = useStudioI18n();
  const { t } = i18n;
  const projectId = project.id;

  const [study, setStudy] = React.useState<DesignStudyDetailView | null>(null);
  const [rounds, setRounds] = React.useState<DesignRoundView[]>([]);
  const [variants, setVariants] = React.useState<DesignVariantDetailView[]>([]);
  const [jobs, setJobs] = React.useState<DesignRenderJobView[]>([]);
  const [comments, setComments] = React.useState<DesignCommentView[]>([]);
  const [decisions, setDecisions] = React.useState<DesignDecisionDetailView[]>([]);
  const [handoff, setHandoff] = React.useState<CreateDesignHandoffResponse | null>(null);
  const [loading, setLoading] = React.useState(true);
  const [error, setError] = React.useState<unknown>(null);
  const [activeTab, setActiveTab] = React.useState<StudyTab>("brief");
  const [inspectorOpen, setInspectorOpen] = React.useState(true);
  const [selectedRoundId, setSelectedRoundId] = React.useState<string | undefined>(undefined);
  const [selectedVariantId, setSelectedVariantId] = React.useState<string | undefined>(undefined);
  const [renderViewports, setRenderViewports] =
    React.useState<RenderViewportId[]>(DEFAULT_RENDER_VIEWPORTS);
  const [notice, setNotice] = React.useState<Notice | null>(null);
  const requestSeq = React.useRef(0);
  const studyRef = React.useRef<DesignStudyDetailView | null>(null);
  studyRef.current = study;
  const onStudyUpdatedRef = React.useRef(onStudyUpdated);
  onStudyUpdatedRef.current = onStudyUpdated;

  const resetForStudy = React.useCallback(() => {
    setStudy(null);
    setRounds([]);
    setVariants([]);
    setJobs([]);
    setComments([]);
    setDecisions([]);
    setHandoff(null);
    setError(null);
    setLoading(true);
    setActiveTab("brief");
    setSelectedRoundId(undefined);
    setSelectedVariantId(undefined);
    setRenderViewports(DEFAULT_RENDER_VIEWPORTS);
    setNotice(null);
  }, []);

  const loadAll = React.useCallback(
    async (options: { silent?: boolean } = {}) => {
      if (!permissions.designRead) {
        setLoading(false);
        return;
      }
      const requestId = (requestSeq.current += 1);
      if (!options.silent) {
        setLoading(true);
        setError(null);
      }
      try {
        const [snapshot, roundList, variantList, jobList, commentList, decisionList, handoffResult] =
          await Promise.all([
            api.getStudy(projectId, studyId),
            api.listRounds(projectId, studyId),
            api.listVariants(projectId, studyId),
            api.listRenderJobs(projectId, studyId),
            api.listComments(projectId, studyId),
            api.listDecisions(projectId, studyId),
            api.getHandoff(projectId, studyId),
          ]);
        if (requestId !== requestSeq.current) return;
        setStudy(snapshot.study);
        setRounds(roundList);
        setVariants(variantList);
        setJobs(jobList);
        setComments(commentList);
        setDecisions(decisionList);
        setHandoff(handoffResult);
        setLoading(false);
        setError(null);
        onStudyUpdatedRef.current?.(snapshot.study);
      } catch (caught) {
        if (requestId !== requestSeq.current) return;
        if (options.silent) return;
        setError(caught);
        setLoading(false);
      }
    },
    [api, permissions.designRead, projectId, studyId],
  );

  React.useEffect(() => {
    resetForStudy();
    if (!permissions.designRead) {
      setLoading(false);
      return;
    }
    void loadAll();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [studyId, permissions.designRead]);

  const activeJob = React.useMemo(
    () => jobs.find((job) => job.state === "queued" || job.state === "running"),
    [jobs],
  );

  React.useEffect(() => {
    if (!pollIntervalMs || pollIntervalMs <= 0 || !activeJob || !permissions.designRead) {
      return undefined;
    }
    const timer = window.setInterval(() => {
      void loadAll({ silent: true });
    }, pollIntervalMs);
    return () => window.clearInterval(timer);
  }, [activeJob, loadAll, permissions.designRead, pollIntervalMs]);

  const effectiveRoundId = React.useMemo(() => {
    if (selectedRoundId && rounds.some((round) => round.id === selectedRoundId)) {
      return selectedRoundId;
    }
    if (
      study?.active_round_id &&
      rounds.some((round) => round.id === study.active_round_id)
    ) {
      return study.active_round_id;
    }
    return [...rounds].sort((a, b) => b.round_number - a.round_number)[0]?.id;
  }, [rounds, selectedRoundId, study?.active_round_id]);

  const roundVariants = React.useMemo(
    () =>
      variants
        .filter((variant) => variant.round_id === effectiveRoundId)
        .sort((a, b) => a.position - b.position || a.name.localeCompare(b.name)),
    [variants, effectiveRoundId],
  );
  const effectiveVariant =
    roundVariants.find((variant) => variant.id === selectedVariantId) ??
    roundVariants.find((variant) => variant.id === study?.selected_variant_id) ??
    roundVariants.find((variant) => variant.state === "ready") ??
    roundVariants[0];
  const effectiveVariantId = effectiveVariant?.id;
  const selectedRound = rounds.find((round) => round.id === effectiveRoundId);

  const refreshDerived = React.useCallback(async () => {
    const [roundList, variantList, jobList] = await Promise.all([
      api.listRounds(projectId, studyId),
      api.listVariants(projectId, studyId),
      api.listRenderJobs(projectId, studyId),
    ]);
    setRounds(roundList);
    setVariants(variantList);
    setJobs(jobList);
  }, [api, projectId, studyId]);

  const performDecision = React.useCallback(
    async (input: {
      kind: CreateDesignDecisionRequest["decision"];
      variantId?: string;
      feedback?: string;
    }): Promise<DesignDecisionResponse> => {
      const current = studyRef.current;
      if (!current) throw new Error("Study is not loaded.");
      const response = input.variantId
        ? await api.createVariantDecision(
            projectId,
            studyId,
            input.variantId,
            {
              decision: input.kind as Exclude<CreateDesignDecisionRequest["decision"], "approve_brief">,
              ...(input.feedback !== undefined ? { feedback: input.feedback } : {}),
            },
            current.revision,
          )
        : await api.createDecision(
            projectId,
            studyId,
            {
              decision: input.kind,
              ...(input.feedback !== undefined ? { feedback: input.feedback } : {}),
            },
            current.revision,
          );
      setStudy(response.study);
      onStudyUpdatedRef.current?.(response.study);
      setDecisions((previous) => [
        response.decision,
        ...previous.filter((decision) => decision.id !== response.decision.id),
      ]);
      try {
        await refreshDerived();
      } catch {
        if (response.variant) {
          setVariants((previous) =>
            previous.map((variant) =>
              variant.id === response.variant?.id ? response.variant : variant,
            ),
          );
        }
      }
      if (input.kind === "request_revision" && response.study.active_round_id) {
        setSelectedRoundId(response.study.active_round_id);
        setSelectedVariantId(undefined);
      }
      if (input.kind === "approve_variant" && input.variantId) {
        setSelectedVariantId(input.variantId);
      }
      const noticeKey: StudioMessageKey =
        input.kind === "approve_brief"
          ? "studio.decision.briefApproved"
          : input.kind === "approve_variant"
            ? "studio.decision.approved"
            : input.kind === "reject_variant"
              ? "studio.decision.rejected"
              : "studio.decision.revisionRequested";
      setNotice({ key: noticeKey });
      return response;
    },
    [api, projectId, refreshDerived, studyId],
  );

  const saveBrief = React.useCallback(
    async (input: { title: string; brief: string | null }) => {
      const current = studyRef.current;
      if (!current) throw new Error("Study is not loaded.");
      const snapshot = await api.updateBrief(
        projectId,
        studyId,
        { title: input.title, brief: input.brief },
        current.revision,
      );
      setStudy(snapshot.study);
      onStudyUpdatedRef.current?.(snapshot.study);
      try {
        await refreshDerived();
      } catch {
        // Derived lists refresh on next explicit reload; the study revision is authoritative.
      }
      setNotice({ key: "studio.brief.saved" });
    },
    [api, projectId, refreshDerived, studyId],
  );

  const createHandoff = React.useCallback(
    async (
      input: CreateDesignHandoffRequest,
      expectedRevision?: number,
    ): Promise<CreateDesignHandoffResponse> => {
      const current = studyRef.current;
      if (!current) throw new Error("Study is not loaded.");
      const response = await api.createHandoff(
        projectId,
        studyId,
        input,
        expectedRevision ?? current.revision,
      );
      setHandoff(response);
      onHandoffCreated?.(response);
      setNotice({
        key: response.replayed ? "studio.decision.handoffReplayed" : "studio.decision.handoffCreated",
      });
      return response;
    },
    [api, onHandoffCreated, projectId, studyId],
  );

  const createComment = React.useCallback(
    async (input: CreateDesignCommentRequest): Promise<DesignCommentView> => {
      const created = await api.createComment(projectId, studyId, input);
      setComments((previous) => [created, ...previous.filter((item) => item.id !== created.id)]);
      setNotice({ key: "studio.comments.added" });
      return created;
    },
    [api, projectId, studyId],
  );

  const applyRenderResponse = React.useCallback(
    (response: RequestDesignRenderResponse, noticeKey: StudioMessageKey) => {
      setStudy(response.study);
      onStudyUpdatedRef.current?.(response.study);
      setJobs((previous) => [
        response.job,
        ...previous.filter((job) => job.id !== response.job.id),
      ]);
      setNotice({ key: noticeKey });
      void refreshDerived().catch(() => undefined);
    },
    [refreshDerived],
  );

  const handleRebuildRequested = React.useCallback(
    (_variantId: string, _response: StudioRebuildResponse) => {
      setNotice({ key: "studio.preview.rebuildRequested" });
      void loadAll({ silent: true });
    },
    [loadAll],
  );

  if (!permissions.designRead) {
    return (
      <div
        data-study-detail="blocked"
        className="flex min-h-0 flex-1 items-center justify-center bg-window p-4"
      >
        <div
          role="alert"
          className="grid max-w-md gap-2 rounded-md border border-warning-border bg-panel p-4 text-sm"
        >
          <h2 className="inline-flex items-center gap-2 text-base font-semibold text-primary">
            <ShieldAlert className="size-4 text-warning" aria-hidden="true" />
            {t("studio.session.humanOnlyTitle")}
          </h2>
          <p className="text-xs text-secondary">{t("studio.session.humanOnlyBody")}</p>
          <div>
            <Button
              variant="secondary"
              size="sm"
              onClick={onBack}
              className="motion-reduce:transition-none"
            >
              <ArrowLeft className="size-3.5" aria-hidden="true" />
              {t("studio.study.back")}
            </Button>
          </div>
        </div>
      </div>
    );
  }

  if (loading && !study) {
    return (
      <div
        data-study-detail="loading"
        role="status"
        className="flex min-h-0 flex-1 items-center justify-center bg-window p-6 text-xs text-secondary"
      >
        {t("studio.studyLoading")}
      </div>
    );
  }

  if (error || !study) {
    const stateKind = isRevokedError(error)
      ? "revoked"
      : isNetworkError(error)
        ? "offline"
        : "error";
    return (
      <div
        data-study-detail={stateKind}
        className="flex min-h-0 flex-1 items-center justify-center bg-window p-4"
      >
        <div
          role="alert"
          className="grid max-w-md gap-2 rounded-md border border-danger-border bg-panel p-4 text-sm"
        >
          <h2 className="text-base font-semibold text-primary">
            {stateKind === "revoked"
              ? t("studio.session.revokedTitle")
              : stateKind === "offline"
                ? t("studio.session.offlineTitle")
                : t("studio.study.loadError")}
          </h2>
          <p className="text-xs text-secondary">
            {stateKind === "revoked"
              ? t("studio.session.revokedBody")
              : stateKind === "offline"
                ? t("studio.session.offlineBody")
                : localizedError(i18n, error)}
          </p>
          <div className="flex items-center gap-1.5">
            <Button
              variant="primary"
              size="sm"
              onClick={() => void loadAll()}
              className="motion-reduce:transition-none"
            >
              <RefreshCw className="size-3.5" aria-hidden="true" />
              {t("common.retry")}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={onBack}
              className="motion-reduce:transition-none"
            >
              <ArrowLeft className="size-3.5" aria-hidden="true" />
              {t("studio.study.back")}
            </Button>
          </div>
        </div>
      </div>
    );
  }

  const source = briefSource?.projectId === projectId && briefSource.studyId === study.id
    && briefSource.briefId.trim() ? briefSource : undefined;

  return (
    <div
      data-study-detail="loaded"
      data-study-id={study.id}
      data-study-state={study.state}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-window"
    >
      <header className="flex min-h-10 shrink-0 flex-wrap items-center gap-2 border-b border-subtle bg-panel px-3 py-1">
        <Button
          variant="ghost"
          size="xs"
          onClick={onBack}
          data-study-back="true"
          className="motion-reduce:transition-none"
        >
          <ArrowLeft className="size-3.5" aria-hidden="true" />
          {t("studio.study.back")}
        </Button>
        <h2
          data-study-title="true"
          className="min-w-0 text-base font-semibold text-primary [overflow-wrap:anywhere]"
        >
          {study.title}
        </h2>
        <Badge variant={studyStateBadge(study.state)} data-study-status={study.state}>
          {t(`studio.state.${study.state}` as const)}
        </Badge>
        <span className="shrink-0 font-mono text-xs text-muted">
          {t("studio.study.revision", { revision: study.revision })}
        </span>
        <div className="ml-auto flex flex-wrap items-center gap-1">
          {onOpenBrief ? (
            <Button
              variant="secondary"
              size="sm"
              onClick={() => {
                if (!source) onOpenBrief(projectId);
                else if (source.screenId?.trim()) onOpenBrief(projectId, source.briefId, source.screenId);
                else onOpenBrief(projectId, source.briefId);
              }}
            >
              <ExternalLink className="size-3.5" aria-hidden="true" />
              {source?.screenId?.trim() ? t("studio.study.sourceScreen")
                : source ? t("studio.study.sourceDocument") : t("studio.study.projectBrief")}
            </Button>
          ) : null}
          {study.task_id && onOpenTask ? (
            <Button
              variant="ghost"
              size="xs"
              onClick={() => onOpenTask(study.task_id ?? "", projectId)}
              data-study-task-link="true"
              className="motion-reduce:transition-none"
            >
              <ExternalLink className="size-3" aria-hidden="true" />
              {t("studio.study.taskLink")}
            </Button>
          ) : null}
          <Button
            variant="ghost"
            size="xs"
            onClick={() => void loadAll()}
            aria-label={t("common.refresh")}
            data-study-refresh="true"
            className="motion-reduce:transition-none"
          >
            <RefreshCw className="size-3.5" aria-hidden="true" />
          </Button>
          <Button
            variant="ghost"
            size="xs"
            onClick={() => setInspectorOpen((open) => !open)}
            aria-label={
              inspectorOpen ? t("studio.study.inspector.hide") : t("studio.study.inspector.show")
            }
            aria-pressed={inspectorOpen}
            data-inspector-toggle="true"
            className="motion-reduce:transition-none"
          >
            {inspectorOpen ? (
              <PanelRightClose className="size-3.5" aria-hidden="true" />
            ) : (
              <PanelRightOpen className="size-3.5" aria-hidden="true" />
            )}
          </Button>
        </div>
      </header>

      {notice ? (
        <div
          role="status"
          aria-live="polite"
          data-studio-notice={notice.key}
          className="border-b border-success-border bg-success-bg px-3 py-1 text-sm text-success"
        >
          {t(notice.key, notice.params)}
        </div>
      ) : null}

      <div className="flex min-h-0 min-w-0 flex-1">
        <VariantStage
          api={api}
          projectId={projectId}
          studyId={study.id}
          study={study}
          rounds={rounds}
          variants={variants}
          selectedRoundId={effectiveRoundId}
          onSelectRound={(roundId) => {
            setSelectedRoundId(roundId);
            setSelectedVariantId(undefined);
          }}
          selectedVariantId={effectiveVariantId}
          onSelectVariant={setSelectedVariantId}
          permissions={permissions}
          onOpenRender={() => setActiveTab("render")}
          onRebuildRequested={handleRebuildRequested}
        />

        {inspectorOpen ? (
          <aside
            data-studio-inspector="true"
            className={cn(
              "flex w-[23rem] max-w-[48%] shrink-0 flex-col border-l border-subtle bg-panel",
            )}
          >
            <Tabs
              value={activeTab}
              onValueChange={(value) => setActiveTab(value as StudyTab)}
              className="flex min-h-0 flex-1 flex-col"
            >
              <div className="flex shrink-0 items-center overflow-x-auto border-b border-subtle bg-panel-raised px-1.5 py-1">
                <TabsList aria-label={t("studio.tabs.aria")} className="h-auto flex-wrap">
                  <TabsTrigger value="brief" data-tab="brief" className="h-7 px-2 text-sm">
                    {t("studio.tabs.brief")}
                  </TabsTrigger>
                  <TabsTrigger value="render" data-tab="render" className="h-7 px-2 text-sm">
                    {t("studio.tabs.render")}
                  </TabsTrigger>
                  <TabsTrigger value="comments" data-tab="comments" className="h-7 px-2 text-sm">
                    {t("studio.tabs.comments")}
                  </TabsTrigger>
                  <TabsTrigger value="decision" data-tab="decision" className="h-7 px-2 text-sm">
                    {t("studio.tabs.decision")}
                  </TabsTrigger>
                  <TabsTrigger value="proof" data-tab="proof" className="h-7 px-2 text-sm">
                    {t("studio.tabs.proof")}
                  </TabsTrigger>
                </TabsList>
              </div>
              <TabsContent value="brief" className="min-h-0 flex-1 overflow-auto p-2">
                <BriefPanel
                  study={study}
                  sourceKind={source?.screenId?.trim() ? "screen" : source ? "document" : undefined}
                  rounds={rounds}
                  selectedRoundId={effectiveRoundId}
                  onSelectRound={(roundId) => {
                    setSelectedRoundId(roundId);
                    setSelectedVariantId(undefined);
                  }}
                  permissions={permissions}
                  renderViewports={renderViewports}
                  onRenderViewportsChange={setRenderViewports}
                  onSaveBrief={saveBrief}
                  onApproveBrief={async () => {
                    await performDecision({ kind: "approve_brief" });
                  }}
                  onRequestBriefRevision={async (feedback) => {
                    await performDecision({ kind: "request_revision", feedback });
                  }}
                />
              </TabsContent>
              <TabsContent value="render" className="min-h-0 flex-1 overflow-auto p-2">
                <RenderPanel
                  api={api}
                  projectId={projectId}
                  studyId={study.id}
                  study={study}
                  rounds={rounds}
                  jobs={jobs}
                  permissions={permissions}
                  defaultBranch={project.default_branch}
                  renderViewports={renderViewports}
                  onRenderViewportsChange={setRenderViewports}
                  onRenderQueued={(response) =>
                    applyRenderResponse(
                      response,
                      response.replayed ? "studio.render.replayed" : "studio.render.requested",
                    )
                  }
                  onRenderRetried={(response) =>
                    applyRenderResponse(
                      response,
                      response.replayed ? "studio.render.replayed" : "studio.render.retried",
                    )
                  }
                />
              </TabsContent>
              <TabsContent value="comments" className="min-h-0 flex-1 overflow-auto p-2">
                <CommentsPanel
                  study={study}
                  selectedRound={selectedRound}
                  selectedVariant={effectiveVariant}
                  comments={comments}
                  decisions={decisions}
                  variants={variants}
                  rounds={rounds}
                  permissions={permissions}
                  onCreateComment={createComment}
                />
              </TabsContent>
              <TabsContent value="decision" className="min-h-0 flex-1 overflow-auto p-2">
                <DecisionPanel
                  study={study}
                  variants={variants}
                  decisions={decisions}
                  selectedVariant={effectiveVariant}
                  handoff={handoff}
                  permissions={permissions}
                  onDecide={performDecision}
                  onCreateHandoff={createHandoff}
                  {...(onOpenTask ? { onOpenTask } : {})}
                  onReload={() => void loadAll()}
                />
              </TabsContent>
              <TabsContent value="proof" className="min-h-0 flex-1 overflow-auto p-2">
                <VisualProofPanel
                  projectId={projectId}
                  study={study}
                  selectedVariant={effectiveVariant}
                  handoff={handoff}
                  locale={locale}
                  {...(visualProofCompare ? { visualProofCompare } : {})}
                  {...(visualProofSlot !== undefined ? { visualProofSlot } : {})}
                  {...(onOpenTask ? { onOpenTask } : {})}
                />
              </TabsContent>
            </Tabs>
          </aside>
        ) : null}
      </div>
    </div>
  );
}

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
  briefProjectDeepLink,
  briefStepDeepLink,
  normalizeBriefSelectionState,
} from "../../lib/deep-links";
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
import { isStudioEvent } from "../../lib/events/types";
import { CommentsPanel } from "./CommentsPanel";
import { DecisionPanel } from "./DecisionPanel";
import { isNetworkError, isRevokedError, isStudyAccessLost, localizedError } from "./errors";
import { GenerationPanel } from "./GenerationPanel";
import { studyStateBadge } from "./helpers";
import { useStudioI18n } from "./i18n";
import { useJobKey } from "./useJobKey";
import type { StudioMessageKey, StudioTranslateParams } from "./catalog";
import type { StudioPermissions } from "./permissions";
import { RenderPanel } from "./RenderPanel";
import { StudioApiError } from "./types";
import type {
  CreateDesignCommentRequest,
  CreateDesignDecisionRequest,
  CreateDesignHandoffRequest,
  CreateDesignHandoffResponse,
  DesignCommentView,
  DesignDecisionDetailView,
  DesignDecisionResponse,
  DesignGenerationJobView,
  DesignGenerationResponse,
  DesignRenderJobView,
  DesignRoundView,
  DesignStudyBriefLinkView,
  DesignStudyDetailView,
  DesignVariantDetailView,
  RequestDesignRenderResponse,
  StudioApi,
  StudioBriefNavigationTarget,
  StudioLocale,
  StudioProjectView,
  StudioRealtimeEvent,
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
  initialVariantId?: string;
  openLinkedBrief?: (target: StudioBriefNavigationTarget) => void;
  configureDesigner?: (() => void) | null;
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
  subscribeEvents?: (listener: (event: StudioRealtimeEvent) => void) => () => void;
}

interface Notice {
  key: StudioMessageKey;
  params?: StudioTranslateParams;
  warning?: boolean;
}

function briefSelectionFromState(state: unknown): {
  selectedNodeIds: string[];
  selectedSketchId?: string;
  state?: Record<string, unknown>;
} {
  const normalized = normalizeBriefSelectionState(state);
  const selectedNodeIds = normalized?.selected_node_ids ?? [];
  const selectedSketchId = normalized?.selected_sketch_id ?? undefined;
  return {
    selectedNodeIds,
    ...(selectedSketchId ? { selectedSketchId } : {}),
    ...(normalized ? { state: normalized } : {}),
  };
}

export function StudyDetail({
  api,
  project,
  studyId,
  initialVariantId,
  openLinkedBrief,
  configureDesigner,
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
  subscribeEvents,
}: StudyDetailProps) {
  const i18n = useStudioI18n();
  const { t } = i18n;
  const projectId = project.id;

  const [study, setStudy] = React.useState<DesignStudyDetailView | null>(null);
  // Mutation responses contain the persisted study only. Keep the last project
  // snapshot until the next successful detail GET, even at the same revision.
  const [renderAvailability, setRenderAvailability] =
    React.useState<DesignStudyDetailView["render_availability"]>();
  const [rounds, setRounds] = React.useState<DesignRoundView[]>([]);
  const [variants, setVariants] = React.useState<DesignVariantDetailView[]>([]);
  const [jobs, setJobs] = React.useState<DesignRenderJobView[]>([]);
  const [generationJobs, setGenerationJobs] = React.useState<DesignGenerationJobView[]>([]);
  const [comments, setComments] = React.useState<DesignCommentView[]>([]);
  const [decisions, setDecisions] = React.useState<DesignDecisionDetailView[]>([]);
  const [handoff, setHandoff] = React.useState<CreateDesignHandoffResponse | null>(null);
  const [storedLink, setBriefLink] = React.useState<DesignStudyBriefLinkView | null>(null);
  const [loading, setLoading] = React.useState(true);
  const [error, setError] = React.useState<unknown>(null);
  const [stale, setStale] = React.useState(false);
  const [activeTab, setActiveTab] = React.useState<StudyTab>("brief");
  const [inspectorOpen, setInspectorOpen] = React.useState(true);
  const [selectedRoundId, setSelectedRoundId] = React.useState<string | undefined>(undefined);
  const [selectedVariantId, setSelectedVariantId] = React.useState<string | undefined>(undefined);
  const [renderViewports, setRenderViewports] =
    React.useState<RenderViewportId[]>(DEFAULT_RENDER_VIEWPORTS);
  const [notice, setNotice] = React.useState<Notice | null>(null);
  const flight = React.useRef<{ refresh: boolean } | null>(null);
  const studyRef = React.useRef<DesignStudyDetailView | null>(null);
  const generationKey = useJobKey();
  const onStudyUpdatedRef = React.useRef(onStudyUpdated);
  onStudyUpdatedRef.current = onStudyUpdated;

  const resetForStudy = React.useCallback(() => {
    studyRef.current = null;
    setStudy(null);
    setRenderAvailability(undefined);
    setRounds([]);
    setVariants([]);
    setJobs([]);
    setGenerationJobs([]);
    setStale(false);
    setComments([]);
    setDecisions([]);
    setHandoff(null);
    setBriefLink(null);
    setError(null);
    setLoading(true);
    setActiveTab("brief");
    setSelectedRoundId(undefined);
    setSelectedVariantId(initialVariantId);
    setRenderViewports(DEFAULT_RENDER_VIEWPORTS);
    setNotice(null);
  }, [initialVariantId]);

  const loadAll = React.useCallback(
    async function refreshStudy(options: { silent?: boolean; poll?: boolean } = {}) {
      if (!permissions.designRead) {
        setLoading(false);
        return;
      }
      if (flight.current) {
        // Timer ticks do not invalidate an in-flight snapshot. Real changes
        // during a read need one follow-up, regardless of the event count.
        if (!options.poll) flight.current.refresh = true;
        return;
      }
      const request = { refresh: false };
      flight.current = request;
      if (!options.silent) {
        setLoading(true);
        setError(null);
      }
      try {
        // A fast transient error on a secondary route must not mask a later
        // permission denial. Drain transient failures, fail closed immediately.
        let failure: { error: unknown } | undefined;
        const checked = async <T,>(read: () => Promise<T>): Promise<T | undefined> => {
          try {
            return await read();
          } catch (error) {
            if (isStudyAccessLost(error)) throw error;
            // Retry just this GET, once, on a transient server response. Polls
            // already have their own cadence. Never repeat a generation POST.
            if (!options.silent && error instanceof StudioApiError &&
                error.retryable && error.status >= 500 && flight.current === request) {
              try {
                return await read();
              } catch (retryError) {
                if (isStudyAccessLost(retryError)) throw retryError;
                failure ??= { error: retryError };
                return undefined;
              }
            }
            failure ??= { error };
            return undefined;
          }
        };
        const briefLinkPromise: Promise<DesignStudyBriefLinkView | null> =
          typeof api.getBriefLink === "function"
            ? api.getBriefLink(projectId, studyId).catch(() => null)
            : Promise.resolve(null);
        const [
          snapshot,
          roundList,
          variantList,
          jobList,
          generationList,
          commentList,
          decisionList,
          handoffResult,
          briefLinkResult,
        ] = await Promise.all([
          checked(() => api.getStudy(projectId, studyId)),
          checked(() => api.listRounds(projectId, studyId)),
          checked(() => api.listVariants(projectId, studyId)),
          checked(() => api.listRenderJobs(projectId, studyId)),
          checked(() => api.listGenerationJobs?.(projectId, studyId) ?? Promise.resolve([])),
          checked(() => api.listComments(projectId, studyId)),
          checked(() => api.listDecisions(projectId, studyId)),
          permissions.canReadHandoff ? checked(() => api.getHandoff(projectId, studyId)) : null,
          briefLinkPromise,
        ]);
        if (flight.current !== request) return;
        if (failure) throw failure.error;
        if (!snapshot || !roundList || !variantList || !jobList || !generationList ||
            !commentList || !decisionList || handoffResult === undefined) throw new Error("Incomplete study");
        // The worker can commit between the detail and variant GETs. A terminal
        // study stops polling, so reconcile the active round before displaying it.
        const currentRound = snapshot.study.active_round_id;
        const justGenerated = snapshot.study.state === "variants_ready" &&
          snapshot.study.generation_state === "succeeded" && currentRound;
        const [currentRounds, currentVariants] = await Promise.all([
          justGenerated && !roundList.some(round => round.id === currentRound)
            ? api.listRounds(projectId, studyId) : roundList,
          justGenerated && !variantList.some(variant => variant.round_id === currentRound)
            ? api.listVariants(projectId, studyId) : variantList,
        ]);
        if (flight.current !== request) return;
        if (studyRef.current && snapshot.study.revision < studyRef.current.revision) {
          setLoading(false);
          return;
        }
        studyRef.current = snapshot.study;
        setStudy(snapshot.study);
        setRenderAvailability(snapshot.study.render_availability);
        if (snapshot.study.state !== "generating") {
          setNotice((current) => current?.key.startsWith("studio.generation.") ? null : current);
        }
        if (snapshot.study.state !== "rendering") {
          setNotice((current) => current?.key.startsWith("studio.render.") ? null : current);
        }
        setStale(false);
        setRounds(currentRounds);
        setVariants(currentVariants);
        setJobs(jobList);
        setGenerationJobs(generationList);
        setComments(commentList);
        setDecisions(decisionList);
        setHandoff(handoffResult);
        setBriefLink(briefLinkResult);
        setLoading(false);
        setError(null);
        onStudyUpdatedRef.current?.(snapshot.study);
      } catch (caught) {
        if (flight.current !== request) return;
        if (isStudyAccessLost(caught)) {
          request.refresh = false;
          resetForStudy();
        } else if (options.silent) {
          setStale(true);
          return;
        }
        setError(caught);
        setLoading(false);
      } finally {
        if (flight.current === request) {
          flight.current = null;
          if (request.refresh) void refreshStudy({ silent: true });
        }
      }
    },
    [api, permissions.designRead, permissions.canReadHandoff, projectId, studyId, resetForStudy],
  );

  React.useEffect(() => {
    resetForStudy();
    if (!permissions.designRead) {
      setLoading(false);
      return;
    }
    void loadAll();
    return () => { flight.current = null; studyRef.current = null; };
  }, [loadAll, resetForStudy, permissions.designRead]);

  const activeJob = React.useMemo(
    () => jobs.find((job) => job.state === "queued" || job.state === "running"),
    [jobs],
  );
  const activeGeneration = React.useMemo(
    () =>
      study?.state === "generating" ||
      study?.generation_state === "queued" ||
      study?.generation_state === "running" ||
      generationJobs.some((job) => job.state === "queued" || job.state === "running"),
    [generationJobs, study?.generation_state, study?.state],
  );

  React.useEffect(() => {
    if (
      !pollIntervalMs ||
      pollIntervalMs <= 0 ||
      (!activeJob && !activeGeneration) ||
      !permissions.designRead
    ) {
      return undefined;
    }
    const timer = window.setInterval(() => {
      void loadAll({ silent: true, poll: true });
    }, pollIntervalMs);
    return () => window.clearInterval(timer);
  }, [activeGeneration, activeJob, loadAll, permissions.designRead, pollIntervalMs]);

  // Live updates from the shell SSE/reconciliation event bridge. Authoritative snapshots are
  // re-fetched on matching design and rebuild events so generation progress, variants, decisions and
  // handoff state update without a manual refresh.
  React.useEffect(() => {
    if (!subscribeEvents || !permissions.designRead) return undefined;
    return subscribeEvents((event) => {
      if (!event || typeof event.type !== "string") return;
      if (event.project_id && event.project_id !== projectId) return;
      if (event.type === "task.status_changed") {
        if (event.resource?.kind === "task" && event.resource.id === handoff?.implementation_task.id) {
          void loadAll({ silent: true });
        }
        return;
      }
      if (!isStudioEvent(event.type)) return;
      const payloadStudyId =
        typeof event.payload?.study_id === "string" ? event.payload.study_id : undefined;
      const resourceStudyId =
        event.resource?.kind === "design_study" ? event.resource.id : undefined;
      if (
        payloadStudyId &&
        payloadStudyId !== studyId &&
        resourceStudyId !== studyId
      ) {
        return;
      }
      if (
        !payloadStudyId &&
        resourceStudyId &&
        resourceStudyId !== studyId
      ) {
        return;
      }
      if (event.type === "preview.rebuild.failed" || event.type === "preview.rebuild.succeeded") {
        setNotice((current) => current?.key.startsWith("studio.preview.") ? null : current);
      }
      void loadAll({ silent: true });
    });
  }, [handoff?.implementation_task.id, loadAll, permissions.designRead, projectId, studyId, subscribeEvents]);

  const briefLink = storedLink && (storedLink.project_id !== projectId || storedLink.study_id !== studyId || storedLink.broken)
    ? { ...storedLink, target_available: false, revision_changed: false }
    : storedLink;
  // Resolve the variant before filtering by round. A manual round change supersedes the link.
  const requestedVariant = variants.find(v => v.study_id === studyId && v.id === selectedVariantId)
    ?? (!selectedRoundId && briefLink?.target_available
      ? variants.find(v => v.study_id === studyId && v.id === briefLink.variant_id) : undefined);
  const effectiveRoundId = React.useMemo(() => {
    if (selectedRoundId && rounds.some((round) => round.id === selectedRoundId)) {
      return selectedRoundId;
    }
    if (requestedVariant && rounds.some(r => r.study_id === studyId && r.id === requestedVariant.round_id)) {
      return requestedVariant.round_id;
    }
    if (
      study?.active_round_id &&
      rounds.some((round) => round.id === study.active_round_id)
    ) {
      return study.active_round_id;
    }
    return [...rounds].sort((a, b) => b.round_number - a.round_number)[0]?.id;
  }, [rounds, selectedRoundId, study?.active_round_id, requestedVariant, studyId]);

  const roundVariants = React.useMemo(
    () =>
      variants
        .filter((variant) => variant.round_id === effectiveRoundId)
        .sort((a, b) => a.position - b.position || a.name.localeCompare(b.name)),
    [variants, effectiveRoundId],
  );
  const effectiveVariant =
    roundVariants.find((variant) => variant.id === requestedVariant?.id) ??
    roundVariants.find((variant) => variant.id === study?.selected_variant_id) ??
    roundVariants.find((variant) => variant.state === "ready") ??
    roundVariants[0];
  const effectiveVariantId = effectiveVariant?.id;
  const selectedRound = rounds.find((round) => round.id === effectiveRoundId);
  const linkedSelection = briefSelectionFromState(briefLink?.state);
  const linkedVariantId = effectiveVariantId ?? briefLink?.variant_id;
  const briefLinkNavigation =
    briefLink && briefLink.target_available
      ? {
          projectId,
          briefId: briefLink.brief_id,
          revision: briefLink.brief_revision,
          nodeId: briefLink.node_id,
          screen: briefLink.screen,
          studyId: study?.id ?? studyId,
          ...(linkedVariantId ? { variantId: linkedVariantId } : {}),
          ...(linkedSelection.state ? { state: linkedSelection.state } : {}),
        }
      : null;


  // An event can deliver the resulting revision (or a newer one) before
  // the POST returns. Keep that snapshot, including its newer job state.
  const acceptMutation = React.useCallback((next: DesignStudyDetailView) => {
    const current = studyRef.current;
    if (!current || current.id !== next.id || current.project_id !== next.project_id ||
        next.revision <= current.revision) return false;
    studyRef.current = next;
    setStudy(next);
    onStudyUpdatedRef.current?.(next);
    return true;
  }, []);

  const refreshDerived = React.useCallback(async () => {
    const base = studyRef.current;
    const generationPromise: Promise<DesignGenerationJobView[]> =
      typeof api.listGenerationJobs === "function"
        ? api.listGenerationJobs(projectId, studyId)
        : Promise.resolve([]);
    const briefLinkPromise: Promise<DesignStudyBriefLinkView | null> =
      typeof api.getBriefLink === "function"
        ? api.getBriefLink(projectId, studyId).catch(() => null)
        : Promise.resolve(null);
    const [roundList, variantList, jobList, generationList, briefLinkResult] =
      await Promise.all([
        api.listRounds(projectId, studyId),
        api.listVariants(projectId, studyId),
        api.listRenderJobs(projectId, studyId),
        generationPromise,
        briefLinkPromise,
      ]);
    if (!base || base !== studyRef.current) return;
    setRounds(roundList);
    setVariants(variantList);
    setJobs(jobList);
    setGenerationJobs(generationList);
    if (typeof api.getBriefLink === "function") setBriefLink(briefLinkResult);
  }, [api, projectId, studyId]);

  const performDecision = React.useCallback(
    async (input: {
      kind: CreateDesignDecisionRequest["decision"];
      revision: number;
      variantId?: string;
      variantRevision?: number;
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
              expected_variant_revision: input.variantRevision,
              ...(input.feedback !== undefined ? { feedback: input.feedback } : {}),
            },
            input.revision,
          )
        : await api.createDecision(
            projectId,
            studyId,
            {
              decision: input.kind,
              ...(input.feedback !== undefined ? { feedback: input.feedback } : {}),
            },
            input.revision,
          );
      if (!acceptMutation(response.study)) return response;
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
    [acceptMutation, api, projectId, refreshDerived, studyId],
  );

  const saveBrief = React.useCallback(
    async (input: { title: string; brief: string | null }, revision: number) => {
      const current = studyRef.current;
      if (!current) throw new Error("Study is not loaded.");
      const snapshot = await api.updateBrief(
        projectId,
        studyId,
        { title: input.title, brief: input.brief },
        revision,
      );
      if (!acceptMutation(snapshot.study)) return;
      try {
        await refreshDerived();
      } catch {
        // Derived lists refresh on next explicit reload; the study revision is authoritative.
      }
      setNotice({ key: "studio.brief.saved" });
    },
    [acceptMutation, api, projectId, refreshDerived, studyId],
  );

  const createHandoff = React.useCallback(
    async (
      input: CreateDesignHandoffRequest,
      expectedRevision?: number,
    ): Promise<CreateDesignHandoffResponse> => {
      const current = studyRef.current;
      if (!current || !permissions.canReadHandoff || !permissions.canDecideDesign) {
        throw new Error("Handoff is unavailable.");
      }
      const response = await api.createHandoff(
        projectId,
        studyId,
        input,
        expectedRevision ?? current.revision,
      );
      if (current !== studyRef.current) return response;
      setHandoff(response);
      onHandoffCreated?.(response);
      setNotice({
        key: response.replayed ? "studio.decision.handoffReplayed" : "studio.decision.handoffCreated",
      });
      return response;
    },
    [api, onHandoffCreated, permissions.canReadHandoff, permissions.canDecideDesign, projectId, studyId],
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
      if (!acceptMutation(response.study)) return;
      setJobs((previous) => [
        response.job,
        ...previous.filter((job) => job.id !== response.job.id),
      ]);
      setNotice({ key: noticeKey });
      void loadAll({ silent: true });
    },
    [acceptMutation, loadAll],
  );

  const handleRebuildRequested = React.useCallback(
    (_variantId: string, response: StudioRebuildResponse) => {
      const failed = !response.requested || ["failed", "cancelled", "unrecoverable"].includes(response.status ?? "");
      setNotice({
        key: response.replayed ? "studio.preview.rebuildReplayed"
          : failed ? "studio.preview.rebuildError" : "studio.preview.rebuildRequested",
        warning: failed,
      });
      void loadAll({ silent: true });
    },
    [loadAll],
  );

  const retryGeneration = React.useCallback(
    async (jobId: string): Promise<DesignGenerationResponse> => {
      const current = studyRef.current;
      if (!current) throw new Error("Study is not loaded.");
      const response = await api.retryGeneration(
        projectId,
        studyId,
        jobId,
        current.revision,
        generationKey(projectId, studyId, current.revision, jobId),
      );
      if (!acceptMutation(response.study)) return response;
      setGenerationJobs((previous) => [
        response.job,
        ...previous.filter((job) => job.id !== response.job.id),
      ]);
      setNotice({
        key: response.replayed ? "studio.generation.replayed" : "studio.generation.retried",
      });
      void loadAll({ silent: true });
      return response;
    },
    [acceptMutation, api, generationKey, loadAll, projectId, studyId],
  );

  const requestGeneration = React.useCallback(
    async (variantCount: 2 | 3): Promise<DesignGenerationResponse> => {
      const current = studyRef.current;
      if (!current) throw new Error("Study is not loaded.");
      const response = await api.requestGeneration(
        projectId,
        studyId,
        { variant_count: variantCount },
        current.revision,
        generationKey(projectId, studyId, current.revision, variantCount),
      );
      if (!acceptMutation(response.study)) return response;
      setGenerationJobs((previous) => [
        response.job,
        ...previous.filter((job) => job.id !== response.job.id),
      ]);
      setNotice({
        key: response.replayed ? "studio.generation.replayed" : "studio.generation.requested",
      });
      setSelectedRoundId(undefined);
      setSelectedVariantId(undefined);
      void loadAll({ silent: true });
      return response;
    },
    [acceptMutation, api, generationKey, loadAll, projectId, studyId],
  );

  const loadHandoff = React.useCallback(async () => {
    const current = studyRef.current;
    if (!current || !permissions.canReadHandoff) throw new Error("Handoff is unavailable.");
    const result = await api.getHandoff(projectId, studyId);
    if (current !== studyRef.current) return result;
    if (result) {
      setHandoff(result);
      onHandoffCreated?.(result);
      setNotice({
        key: result.replayed
          ? "studio.decision.handoffReplayed"
          : "studio.decision.handoffCreated",
      });
    }
    return result;
  }, [api, onHandoffCreated, permissions.canReadHandoff, projectId, studyId]);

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
        <Badge variant="outline" className="hidden lg:inline-flex">
          {t("studio.study.humanOnly")}
        </Badge>
        <div className="ml-auto flex flex-wrap items-center gap-1">
          {onOpenBrief && !briefLink ? (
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

      {briefLink ? (
        <div
          data-study-brief-link={briefLink.target_state}
          className="flex flex-wrap items-center gap-1.5 border-b border-subtle bg-panel-raised px-3 py-1 text-xs text-secondary"
        >
          <span className="font-medium text-primary">{t("studio.briefLink.title")}</span>
          {briefLinkNavigation ? (
            <a
              href={briefStepDeepLink({
                projectId,
                briefId: briefLinkNavigation.briefId,
                revision: briefLinkNavigation.revision,
                nodeId: briefLinkNavigation.nodeId,
                screen: briefLinkNavigation.screen,
                studyId: briefLinkNavigation.studyId,
                ...(briefLinkNavigation.variantId
                  ? { variantId: briefLinkNavigation.variantId }
                  : {}),
                selectedNodeIds: linkedSelection.selectedNodeIds,
                ...(linkedSelection.selectedSketchId
                  ? { selectedSketchId: linkedSelection.selectedSketchId }
                  : {}),
              })}
              data-study-brief-link-anchor="true"
              onClick={(event) => {
                if (!openLinkedBrief) return;
                event.preventDefault();
                const target = briefLinkNavigation;
                openLinkedBrief({
                  projectId: target.projectId,
                  briefId: target.briefId,
                  revision: target.revision,
                  nodeId: target.nodeId,
                  screen: target.screen,
                  studyId: target.studyId,
                  ...(target.variantId ? { variantId: target.variantId } : {}),
                  ...(target.state ? { state: target.state } : {}),
                });
              }}
              className="text-link underline-offset-2 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
            >
              {t("studio.briefLink.back")}
              {briefLink.node_title ? `: ${briefLink.node_title}` : ""}
            </a>
          ) : (
            <span data-study-brief-link-broken="true" className="text-warning">
              {t("studio.briefLink.broken")}
            </span>
          )}
          {briefLink.revision_changed && briefLink.current_brief_revision ? (
            <Badge variant="warning" data-study-brief-link-revision="true">
              {t("studio.briefLink.revisionChanged", {
                revision: briefLink.current_brief_revision,
              })}
            </Badge>
          ) : null}
          {!briefLink.target_available ? (
            <a
              href={briefProjectDeepLink(projectId)}
              data-study-brief-link-fallback="true"
              onClick={(event) => {
                if (!openLinkedBrief) return;
                event.preventDefault();
                openLinkedBrief({ projectId });
              }}
              className="ml-auto text-link underline-offset-2 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
            >
              {t("studio.briefLink.fallback")}
            </a>
          ) : null}
        </div>
      ) : null}

      {stale ? (
        <p role="alert" className="px-3 py-1 text-xs text-warning">{t("studio.generation.stale")}</p>
      ) : null}
      {notice ? (
        <div
          role="status"
          aria-live="polite"
          data-studio-notice={notice.key}
          className={cn("border-b px-3 py-1 text-sm", notice.warning
            ? "border-warning-border bg-warning-bg text-warning"
            : "border-success-border bg-success-bg text-success")}
        >
          {t(notice.key, notice.params)}
        </div>
      ) : null}

      <div className="flex min-h-0 min-w-0 flex-1">
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <GenerationPanel
            study={study}
            jobs={generationJobs}
            renderActive={Boolean(activeJob)}
            variants={variants}
            permissions={permissions}
            onRetryGeneration={retryGeneration}
            onRequestGeneration={requestGeneration}
            onRunOnlyGeneration={async (jobId, studyRevision, loopRevision) => {
              try {
                await api.runOnlyGeneration(projectId, jobId, studyRevision, loopRevision);
              } finally {
                // A lost response can follow a committed selection. Re-read before any further action.
                await loadAll({ silent: true });
              }
            }}
            configureDesigner={configureDesigner}
          />
          <VariantStage
            api={api}
            renderActive={Boolean(activeJob)}
            availability={renderAvailability}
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
        </div>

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
                  renderActive={Boolean(activeJob)}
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
                  onApproveBrief={async (revision) => {
                    await performDecision({ kind: "approve_brief", revision });
                  }}
                  onRequestBriefRevision={async (feedback, revision) => {
                    await performDecision({ kind: "request_revision", feedback, revision });
                  }}
                />
              </TabsContent>
              <TabsContent value="render" className="min-h-0 flex-1 overflow-auto p-2">
                <RenderPanel
                  availability={renderAvailability}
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
                  renderActive={Boolean(activeJob)}
                  variants={variants}
                  decisions={decisions}
                  selectedVariant={effectiveVariant}
                  handoff={handoff}
                  permissions={permissions}
                  onDecide={performDecision}
                  onCreateHandoff={createHandoff}
                  onLoadHandoff={loadHandoff}
                  {...(onOpenTask ? { onOpenTask } : {})}
                  onReload={() => void loadAll()}
                />
              </TabsContent>
              <TabsContent value="proof" className="min-h-0 flex-1 overflow-auto p-2">
                {permissions.canReadHandoff ? (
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
                ) : (
                  <p className="text-sm text-secondary">{t("studio.decision.handoffReadRequired")}</p>
                )}
              </TabsContent>
            </Tabs>
          </aside>
        ) : null}
      </div>
    </div>
  );
}

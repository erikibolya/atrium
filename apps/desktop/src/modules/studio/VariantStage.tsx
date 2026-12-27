import * as React from "react";
import {
  Grid2x2,
  Image as ImageIcon,
  Maximize2,
  Monitor,
  Play,
  Smartphone,
  Square,
  Tablet,
  Wrench,
} from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogTitle,
  Input,
  Select,
  cn,
} from "@atrium/ui";
import {
  adapterLabel,
  canGenerateFromBrief,
  metadataString,
  roundStateBadge,
  shortId,
  variantStateBadge,
  viewportSummary,
} from "./helpers";
import { newIdempotencyKey } from "../../lib/api/idempotency";
import { useStudioI18n } from "./i18n";
import { localizedError } from "./errors";
import { PreviewFrame } from "./PreviewFrame";
import { livePreviewSandbox, sanitizePreviewUrl } from "./preview";
import type { StudioMessageKey } from "./catalog";
import type {
  DesignRoundView,
  DesignStudyDetailView,
  DesignVariantDetailView,
  StudioApi,
  StudioLivePreviewStatusView,
  StudioPreviewDescriptor,
  StudioRebuildResponse,
} from "./types";
import type { StudioPermissions } from "./permissions";

type ViewMode = "single" | "grid";
type MediaMode = "preview" | "screenshot";
type ViewportPreset = "variant" | "desktop" | "tablet" | "phone" | "custom";
type ZoomValue = "fit" | "100" | "75" | "50";

const VIEWPORT_PRESETS: Record<
  Exclude<ViewportPreset, "variant" | "custom">,
  { width: number; height: number }
> = {
  desktop: { width: 1440, height: 900 },
  tablet: { width: 768, height: 1024 },
  phone: { width: 390, height: 844 },
};

export const VIEWPORT_OPTIONS = [
  { id: "desktop", width: 1440, height: 900 },
  { id: "tablet", width: 768, height: 1024 },
  { id: "phone", width: 390, height: 844 },
] as const;

export const VIEWPORT_BOUNDS = { min: 240, max: 7680 };

export interface VariantStageProps {
  api: StudioApi;
  projectId: string;
  studyId: string;
  study: DesignStudyDetailView;
  renderActive?: boolean;
  availability?: DesignStudyDetailView["render_availability"];
  rounds: DesignRoundView[];
  variants: DesignVariantDetailView[];
  selectedRoundId: string | undefined;
  onSelectRound: (roundId: string) => void;
  selectedVariantId: string | undefined;
  onSelectVariant: (variantId: string) => void;
  permissions: StudioPermissions;
  onOpenRender?: () => void;
  onRebuildRequested?: (variantId: string, response: StudioRebuildResponse) => void | Promise<void>;
}

function clampWidth(value: number): number {
  if (!Number.isFinite(value)) return VIEWPORT_BOUNDS.min;
  return Math.min(VIEWPORT_BOUNDS.max, Math.max(VIEWPORT_BOUNDS.min, Math.round(value)));
}

export function VariantStage({
  api,
  projectId,
  studyId,
  study,
  renderActive,
  availability,
  rounds,
  variants,
  selectedRoundId,
  onSelectRound,
  selectedVariantId,
  onSelectVariant,
  permissions,
  onOpenRender,
  onRebuildRequested,
}: VariantStageProps) {
  const i18n = useStudioI18n();
  const { t } = i18n;
  const [viewMode, setViewMode] = React.useState<ViewMode>("single");
  const [media, setMedia] = React.useState<MediaMode>("preview");
  const [fullscreen, setFullscreen] = React.useState(false);
  const [zoom, setZoom] = React.useState<ZoomValue>("fit");
  const [rebuildState, setRebuildState] = React.useState<
    Record<string, { busy?: boolean; error?: unknown; key?: string; revision?: number }>
  >({});
  const [descriptors, setDescriptors] = React.useState<
    Record<string, StudioPreviewDescriptor | null | undefined>
  >({});
  const [descriptorRefresh, setDescriptorRefresh] = React.useState(0);
  const [failedChecks, setFailedChecks] = React.useState<string[]>([]);
  const [livePreview, setLivePreview] = React.useState<
    (StudioLivePreviewStatusView & { observedRevision: number }) | null
  >(null);
  const [livePreviewBusy, setLivePreviewBusy] = React.useState(false);
  const [livePreviewError, setLivePreviewError] = React.useState<unknown>(null);

  const sortedRounds = React.useMemo(
    () => [...rounds].sort((a, b) => a.round_number - b.round_number),
    [rounds],
  );
  const selectedRound =
    sortedRounds.find((round) => round.id === selectedRoundId) ?? sortedRounds.at(-1);
  const roundVariants = React.useMemo(
    () =>
      variants
        .filter((variant) => variant.round_id === selectedRoundId)
        .sort((a, b) => a.position - b.position || a.name.localeCompare(b.name)),
    [variants, selectedRoundId],
  );
  const selectedVariant =
    roundVariants.find((variant) => variant.id === selectedVariantId) ?? roundVariants[0];

  const initialViewport = React.useMemo(() => {
    const viewport = selectedVariant?.viewport ?? { width: 1440, height: 900 };
    return {
      kind: "variant" as ViewportPreset,
      width: viewport.width,
      height: viewport.height,
    };
  }, [selectedVariant?.id]);
  const [viewport, setViewport] = React.useState<{
    kind: ViewportPreset;
    width: number;
    height: number;
  }>(initialViewport);

  React.useEffect(() => {
    if (viewport.kind === "variant" && selectedVariant) {
      setViewport({
        kind: "variant",
        width: selectedVariant.viewport.width,
        height: selectedVariant.viewport.height,
      });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedVariant?.id, selectedVariant?.viewport.width, selectedVariant?.viewport.height, viewport.kind]);

  // A rebuild can fail without advancing either the study or variant revision.
  // Probe again when an authoritative variant list arrives, including on SSE.
  React.useEffect(() => {
    const probe = api.getPreviewDescriptor;
    if (!probe || roundVariants.length === 0) return undefined;
    let cancelled = false;
    const ids = roundVariants.map((variant) => variant.id);
    void Promise.all(
      ids.map((id) =>
        probe
          .call(api, projectId, studyId, id)
          .then((descriptor) => [id, descriptor] as const)
          .catch(() => [id, undefined] as const),
      ),
    ).then((entries) => {
      if (cancelled) return;
      setFailedChecks(entries.filter(([, value]) => value === undefined).map(([id]) => id));
      setDescriptors((previous) => {
        const next = { ...previous };
        for (const [id, descriptor] of entries) next[id] = descriptor;
        return next;
      });
    });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, studyId, roundVariants, study.revision, descriptorRefresh]);

  const liveRequest = React.useRef(0);
  const sessionRevisions = React.useRef(new Map<string, number>());
  const acceptLive = React.useCallback((status: StudioLivePreviewStatusView) => {
    const id = status.session?.id;
    const observedRevision = (id && sessionRevisions.current.get(id)) || study.revision;
    if (id) sessionRevisions.current.set(id, observedRevision);
    setLivePreview({ ...status, observedRevision });
  }, [study.revision]);

  React.useLayoutEffect(() => {
    const sequence = ++liveRequest.current;
    setLivePreview(null);
    setLivePreviewBusy(false);
    setLivePreviewError(null);
    const probe = api.getLivePreview;
    if (!probe) return;
    probe
      .call(api, projectId, studyId)
      .then((status) => {
        if (sequence === liveRequest.current) acceptLive(status);
      })
      .catch((caught: unknown) => {
        if (sequence === liveRequest.current) setLivePreviewError(caught);
      });
    return () => {
      liveRequest.current++;
    };
  }, [api, projectId, studyId, selectedVariant?.id, selectedVariant?.updated_at, acceptLive]);

  const handleStartLivePreview = async () => {
    const start = api.startLivePreview;
    if (!start || !selectedVariant || livePreviewBusy) return;
    const sequence = ++liveRequest.current;
    setLivePreviewBusy(true);
    setLivePreviewError(null);
    try {
      const status = await start.call(api, projectId, studyId, selectedVariant.id);
      if (sequence === liveRequest.current) acceptLive(status);
    } catch (caught) {
      if (sequence === liveRequest.current) setLivePreviewError(caught);
    } finally {
      if (sequence === liveRequest.current) setLivePreviewBusy(false);
    }
  };

  const handleStopLivePreview = async () => {
    const stop = api.stopLivePreview;
    if (!stop || livePreviewBusy) return;
    const sequence = ++liveRequest.current;
    setLivePreviewBusy(true);
    setLivePreviewError(null);
    try {
      const status = await stop.call(api, projectId, studyId);
      if (sequence === liveRequest.current) acceptLive(status);
    } catch (caught) {
      if (sequence === liveRequest.current) setLivePreviewError(caught);
    } finally {
      if (sequence === liveRequest.current) setLivePreviewBusy(false);
    }
  };

  const candidate = livePreview?.enabled && livePreview.session?.study_id === studyId
    ? livePreview.session : undefined;
  const liveSession = candidate && selectedVariant &&
    livePreview?.observedRevision === study.revision && selectedVariant.study_id === studyId &&
    candidate.variant_id === selectedVariant.id &&
    Date.parse(candidate.started_at) >= Math.max(Date.parse(study.updated_at), Date.parse(selectedVariant.updated_at))
    ? candidate : undefined;
  const liveActive =
    candidate !== undefined && !candidate.stopped_at &&
    ((Date.parse(candidate.expires_at) > Date.now() &&
      (candidate.status === "ready" || candidate.status === "starting")) ||
      candidate.status === "stop_failed");
  const liveFrameUrl =
    liveSession?.status === "ready" && liveSession.preview_url &&
    (selectedVariant?.state === "ready" || selectedVariant?.state === "approved") &&
    !liveSession.stopped_at && Date.parse(liveSession.expires_at) > Date.now()
      ? sanitizePreviewUrl(liveSession.preview_url)
      : null;
  const liveVariantRendered =
    selectedVariant?.state === "ready" || selectedVariant?.state === "approved";

  const variantRefs = React.useRef<Record<string, HTMLButtonElement | null>>({});
  const presetRefs = React.useRef<Record<string, HTMLButtonElement | null>>({});
  const fullscreenTriggerRef = React.useRef<HTMLButtonElement | null>(null);
  const dragRef = React.useRef<{ startX: number; startWidth: number } | null>(null);

  const selectVariantByIndex = (index: number, focus = true) => {
    const target = roundVariants[index];
    if (!target) return;
    onSelectVariant(target.id);
    if (focus) {
      requestAnimationFrame(() => variantRefs.current[target.id]?.focus());
    }
  };

  const handleVariantKeyDown = (event: React.KeyboardEvent<HTMLButtonElement>, index: number) => {
    if (event.key === "ArrowRight" || event.key === "ArrowDown") {
      event.preventDefault();
      selectVariantByIndex((index + 1) % roundVariants.length);
    } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
      event.preventDefault();
      selectVariantByIndex((index - 1 + roundVariants.length) % roundVariants.length);
    } else if (event.key === "Home") {
      event.preventDefault();
      selectVariantByIndex(0);
    } else if (event.key === "End") {
      event.preventDefault();
      selectVariantByIndex(roundVariants.length - 1);
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      selectVariantByIndex(index);
    }
  };

  const choosePreset = (preset: Exclude<ViewportPreset, "custom">) => {
    if (preset === "variant") {
      const base = selectedVariant?.viewport ?? { width: 1440, height: 900 };
      setViewport({ kind: "variant", width: base.width, height: base.height });
      return;
    }
    const size = VIEWPORT_PRESETS[preset];
    setViewport({ kind: preset, width: size.width, height: size.height });
  };

  const presetOrder: Array<Exclude<ViewportPreset, "custom">> = [
    "variant",
    "desktop",
    "tablet",
    "phone",
  ];
  const handlePresetKeyDown = (
    event: React.KeyboardEvent<HTMLButtonElement>,
    preset: Exclude<ViewportPreset, "custom">,
  ) => {
    const index = presetOrder.indexOf(preset);
    let nextIndex: number | null = null;
    if (event.key === "ArrowRight" || event.key === "ArrowDown") {
      nextIndex = (index + 1) % presetOrder.length;
    } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
      nextIndex = (index - 1 + presetOrder.length) % presetOrder.length;
    }
    if (nextIndex !== null) {
      event.preventDefault();
      const next = presetOrder[nextIndex];
      if (!next) return;
      choosePreset(next);
      requestAnimationFrame(() => presetRefs.current[next]?.focus());
    }
  };

  const setCustomWidth = (nextWidth: number) => {
    setViewport((previous) => ({
      kind: "custom",
      width: clampWidth(nextWidth),
      height: previous.height,
    }));
  };

  const commitResize = (delta: number) => {
    setViewport((previous) => ({
      kind: "custom",
      width: clampWidth(previous.width + delta),
      height: previous.height,
    }));
  };

  const handleResizeKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? 100 : 20;
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      commitResize(-step);
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      commitResize(step);
    } else if (event.key === "Home") {
      event.preventDefault();
      setViewport((previous) => ({ ...previous, kind: "custom", width: VIEWPORT_BOUNDS.min }));
    } else if (event.key === "End") {
      event.preventDefault();
      setViewport((previous) => ({ ...previous, kind: "custom", width: VIEWPORT_BOUNDS.max }));
    }
  };

  const handleResizePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    dragRef.current = { startX: event.clientX, startWidth: viewport.width };
    const handleMove = (moveEvent: PointerEvent) => {
      const drag = dragRef.current;
      if (!drag) return;
      setCustomWidth(drag.startWidth + (moveEvent.clientX - drag.startX));
    };
    const stop = () => {
      dragRef.current = null;
      window.removeEventListener("pointermove", handleMove);
      window.removeEventListener("pointerup", stop);
      window.removeEventListener("pointercancel", stop);
    };
    window.addEventListener("pointermove", handleMove);
    window.addEventListener("pointerup", stop);
    window.addEventListener("pointercancel", stop);
  };

  const handleRebuild = async (variantId: string) => {
    const previous = rebuildState[variantId];
    if (!api.requestRebuild || previous?.busy) return;
    // Rebuild retries share the same study revision. Retire a key only after
    // acknowledgement, so a lost response and a fresh attempt stay distinct.
    const revision = study.revision;
    const key = previous?.revision === revision && previous.key ? previous.key : newIdempotencyKey();
    setRebuildState((previous) => ({
      ...previous,
      [variantId]: { busy: true, key, revision },
    }));
    let response: StudioRebuildResponse;
    try {
      response = await api.requestRebuild(projectId, studyId, variantId, revision, key);
    } catch (error) {
      setRebuildState((previous) => ({
        ...previous,
        [variantId]: { busy: false, error, key, revision },
      }));
      return;
    }
    setRebuildState((previous) => ({ ...previous, [variantId]: {} }));
    setDescriptorRefresh((value) => value + 1);
    await onRebuildRequested?.(variantId, response);
  };

  const previewUrlFor = (variant: DesignVariantDetailView) =>
    api.variantPreviewUrl({
      projectId,
      studyId,
      variantId: variant.id,
      ...(variant.preview_artifact_id ? { previewArtifactId: variant.preview_artifact_id } : {}),
    });
  const screenshotUrlFor = (variant: DesignVariantDetailView) =>
    api.variantScreenshotUrl({
      projectId,
      studyId,
      variantId: variant.id,
      ...(variant.screenshot_artifact_id
        ? { screenshotArtifactId: variant.screenshot_artifact_id }
        : {}),
    });

  const zoomScale = zoom === "fit" ? 1 : Number(zoom) / 100;
  const scaledWidth = Math.max(1, Math.round(viewport.width * zoomScale));
  const scaledHeight = Math.max(1, Math.round(viewport.height * zoomScale));

  const renderFrame = (
    variant: DesignVariantDetailView,
    options: { grid: boolean; lazy: boolean },
  ) => {
    const rebuild = rebuildState[variant.id] ?? {};
    if (failedChecks.includes(variant.id)) {
      return (
        <div role="alert" className="grid justify-items-center gap-2 p-4 text-xs text-warning">
          {t("studio.preview.checkFailed")}
          <Button size="xs" variant="secondary" onClick={() => setDescriptorRefresh((value) => value + 1)}>
            {t("studio.preview.retryCheck")}
          </Button>
        </div>
      );
    }
    const descriptor = descriptors[variant.id];
    const previewState =
      descriptor && typeof descriptor.state === "string" ? descriptor.state : undefined;
    const previewAvailable =
      previewState !== undefined
        ? previewState === "available"
        : Boolean(variant.preview_artifact_id);
    const screenshotArtifact = descriptor?.artifacts?.find(
      (artifact) => artifact.role === "screenshot",
    );
    const screenshotState =
      typeof screenshotArtifact?.state === "string" ? screenshotArtifact.state : undefined;
    const screenshotAvailable =
      screenshotState !== undefined
        ? screenshotState === "available"
        : Boolean(variant.screenshot_artifact_id);
    const artifactState =
      media === "preview"
        ? previewState && previewState !== "available"
          ? previewState
          : undefined
        : screenshotState && screenshotState !== "available"
          ? screenshotState
          : undefined;
    const latestRebuild = descriptor?.latest_rebuild;
    // Older servers could save a queued attempt before they acquired a study
    // slot. The full descriptor distinguishes it from a dispatched attempt.
    const waitingForSlot = latestRebuild?.state === "queued" &&
      latestRebuild.attempt !== undefined && !latestRebuild.command_id && !latestRebuild.design_render_job_id;
    const latestRebuildActive =
      (latestRebuild?.state === "queued" && !waitingForSlot) || latestRebuild?.state === "running";
    const adapter = variant.renderer_adapter ?? variant.manifest?.adapter?.name ?? selectedRound?.adapter;
    const exhausted = latestRebuild?.attempt !== undefined && latestRebuild.max_attempts !== undefined &&
      latestRebuild.attempt >= latestRebuild.max_attempts && latestRebuild.state !== "succeeded";
    const terminal = latestRebuild?.state === "cancelled" ||
      exhausted ||
      (latestRebuild?.state === "failed" && latestRebuild.retryable === false) ||
      (latestRebuild?.state === "unrecoverable" && latestRebuild.failure_code !== "renderer_unavailable");
    const eligible = variant.round_id === study.active_round_id &&
      (study.state === "variants_ready" || study.state === "approved") &&
      (variant.state === "ready" || variant.state === "approved");
    let rebuildBlocked: string | undefined;
    if (permissions.canRebuild && !rebuild.busy && latestRebuild?.state !== "running") {
      if (!eligible || (terminal && !latestRebuildActive)) rebuildBlocked = t("studio.preview.rebuildBlocked");
      else if (availability?.gate) rebuildBlocked = t(`studio.render.gate.${availability.gate}` as const);
      else if (renderActive && !latestRebuildActive) rebuildBlocked = t("studio.preview.rebuildBusy");
      else if (adapter && availability && !availability.adapters.includes(adapter)) {
        rebuildBlocked = t("studio.render.unavailable", { adapter: adapterLabel(adapter) });
      }
    }
    return (
      <div
        className={cn(
          "h-full w-full overflow-hidden rounded-sm border border-subtle bg-canvas",
          options.grid ? "min-h-[220px]" : "",
        )}
      >
        <PreviewFrame
          key={`${projectId}:${studyId}:${variant.id}:${media}:${variant.updated_at}:${descriptorRefresh}`}
          loadPreview={api.loadPreview}
          artifacts={variant.metadata?.artifacts}
          mode={media}
          src={media === "preview" ? previewUrlFor(variant) : screenshotUrlFor(variant)}
          variantName={variant.name}
          variantState={variant.state}
          hasPreviewArtifact={previewAvailable}
          hasScreenshotArtifact={screenshotAvailable}
          {...(artifactState ? { artifactState } : {})}
          canRebuild={permissions.canRebuild}
          rebuildBlocked={rebuildBlocked}
          onRequestRebuild={api.requestRebuild ? () => handleRebuild(variant.id) : undefined}
          rebuildBusy={Boolean(rebuild.busy) || latestRebuildActive}
          rebuildError={rebuild.error}
          loading={options.lazy ? "lazy" : "eager"}
        />
      </div>
    );
  };

  const renderSingleStage = () => {
    if (!selectedVariant) return null;
    const metadata = selectedVariant.manifest;
    const adapterName = selectedVariant.renderer_adapter ?? metadata?.adapter?.name;
    const adapterVersion = selectedVariant.renderer_version ?? metadata?.adapter?.version;
    const variantMeta = selectedVariant.metadata;
    const sourceRef =
      metadataString(variantMeta, "source_ref") ?? selectedRound?.source_ref;
    const sourceCommit =
      metadata?.source_commit ??
      metadataString(variantMeta, "source_commit") ??
      selectedRound?.source_commit;
    const isolatedRef = metadataString(variantMeta, "isolated_ref");
    const isolatedCommit = metadataString(variantMeta, "isolated_commit");
    const generatedAt = metadata?.generated_at;
    const warnings = selectedVariant.warnings ?? [];
    const generationJobId = metadataString(variantMeta, "generation_job_id");
    return (
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <div
          data-variant-metadata="true"
          className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-subtle bg-panel px-2 py-1 text-xs text-secondary"
        >
          <span className="font-medium text-primary">{selectedVariant.name}</span>
          <Badge variant={variantStateBadge(selectedVariant.state)}>
            {t(`studio.variant.state.${selectedVariant.state}` as const)}
          </Badge>
          <span data-meta="adapter">
            {t("studio.variants.adapter")}: <span className="font-mono">{adapterName ?? "—"}</span>
          </span>
          <span data-meta="adapter-version">
            {t("studio.variants.adapterVersion")}:{" "}
            <span className="font-mono">{adapterVersion ?? "—"}</span>
          </span>
          <span data-meta="source-ref" title={sourceRef ?? undefined}>
            {t("studio.variants.sourceRef")}:{" "}
            <span className="font-mono">{sourceRef ?? "—"}</span>
          </span>
          <span data-meta="source-commit" title={sourceCommit ?? undefined}>
            {t("studio.variants.sourceCommit")}:{" "}
            <span className="font-mono">{sourceCommit ? shortId(sourceCommit, 12) : "—"}</span>
          </span>
          {isolatedRef ? (
            <span data-meta="isolated-ref" title={isolatedRef}>
              {t("studio.variants.isolatedRef")}:{" "}
              <span className="font-mono">{isolatedRef}</span>
            </span>
          ) : null}
          {isolatedCommit ? (
            <span data-meta="isolated-commit" title={isolatedCommit}>
              {t("studio.variants.isolatedCommit")}:{" "}
              <span className="font-mono">{shortId(isolatedCommit, 12)}</span>
            </span>
          ) : null}
          {generationJobId ? (
            <span data-meta="generation-job" className="font-mono text-muted">
              {shortId(generationJobId, 8)}
            </span>
          ) : null}
          <span data-meta="generated-at" title={generatedAt ?? undefined}>
            {t("studio.variants.generatedAt")}:{" "}
            {generatedAt ? i18n.formatDate(generatedAt) : "—"}
          </span>
          {selectedVariant.route ? (
            <span data-meta="route">
              {t("studio.variants.route")}: <span className="font-mono">{selectedVariant.route}</span>
            </span>
          ) : null}
          {selectedVariant.theme ? (
            <span data-meta="theme">
              {t("studio.variants.theme")}: {selectedVariant.theme}
            </span>
          ) : null}
          {!adapterName && !sourceCommit && !generatedAt ? (
            <span className="text-muted">{t("studio.variants.noMetadata")}</span>
          ) : null}
        </div>
        {api.getLivePreview ? (
          <div
            data-live-preview="true"
            className="flex flex-wrap items-center gap-x-2 gap-y-1 border-b border-subtle bg-panel px-2 py-1 text-xs text-secondary"
          >
            <span className="font-medium text-primary">{t("studio.livePreview.title")}</span>
            {livePreviewError ? (
              <span role="alert" className="text-danger">
                {t("studio.livePreview.error")} {localizedError(i18n, livePreviewError)}
              </span>
            ) : null}
            {!livePreview ? (
              <span>{t("studio.livePreview.loading")}</span>
            ) : !livePreview.enabled ? (
              <span data-live-preview-state="disabled">
                {t("studio.livePreview.disabled")}
              </span>
            ) : (
              <>
                <span data-live-preview-state={liveSession?.status ?? (liveActive ? "other" : "idle")}>
                  {liveSession
                    ? t(
                        `studio.livePreview.status.${liveSession.status}` as StudioMessageKey,
                      )
                    : t(liveActive ? "studio.livePreview.other" : "studio.livePreview.idle")}
                </span>
                {liveSession ? (
                  <span data-live-preview-expires="true">
                    {t("studio.livePreview.expires", {
                      time: i18n.formatDate(liveSession.expires_at),
                    })}
                  </span>
                ) : null}
                {permissions.canWriteDesign && liveVariantRendered && !liveActive ? (
                  <Button
                    type="button"
                    variant="secondary"
                    size="xs"
                    disabled={livePreviewBusy}
                    onClick={() => void handleStartLivePreview()}
                    data-live-preview-start="true"
                  >
                    <Play className="size-3" aria-hidden="true" />
                    {livePreviewBusy
                      ? t("studio.livePreview.startingAction")
                      : t("studio.livePreview.start")}
                  </Button>
                ) : null}
                {permissions.canWriteDesign && liveActive ? (
                  <Button
                    type="button"
                    variant="ghost"
                    size="xs"
                    disabled={livePreviewBusy}
                    onClick={() => void handleStopLivePreview()}
                    data-live-preview-stop="true"
                  >
                    <Square className="size-3" aria-hidden="true" />
                    {livePreviewBusy
                      ? t("studio.livePreview.stopping")
                      : t("studio.livePreview.stop")}
                  </Button>
                ) : null}
                {!permissions.canWriteDesign ? (
                  <span>{t("studio.livePreview.needsWrite")}</span>
                ) : null}
              </>
            )}
          </div>
        ) : null}
        {warnings.length > 0 ? (
          <div
            role="status"
            data-variant-warnings="true"
            className="border-b border-warning-border bg-warning-bg px-2 py-1 text-sm text-warning"
          >
            <span className="font-semibold">
              {t("studio.variants.warnings", { count: warnings.length })}:
            </span>{" "}
            {warnings.join(" · ")}
          </div>
        ) : null}
        <div className="flex min-h-0 flex-1 justify-center overflow-auto bg-canvas p-3">
          {liveFrameUrl ? (
            <div
              data-live-preview-frame="true"
              className="relative inline-block w-full max-w-[1280px] self-start align-top"
            >
              <iframe
                data-live-preview-iframe="true"
                src={liveFrameUrl}
                title={t("studio.livePreview.frameTitle", { name: selectedVariant.name })}
                sandbox={livePreviewSandbox(liveFrameUrl)}
                referrerPolicy="no-referrer"
                className="h-[70vh] min-h-80 w-full rounded-sm border border-default bg-panel"
              />
            </div>
          ) : selectedVariant.state === "pending" ? (
            <div className="w-full max-w-md">
              {renderFrame(selectedVariant, { grid: false, lazy: false })}
            </div>
          ) : (
            <div className="relative inline-block max-w-full align-top">
              <div
                data-preview-frame-wrap="true"
                style={{
                  width: zoom === "fit" ? undefined : `${scaledWidth}px`,
                  height: zoom === "fit" ? undefined : `${scaledHeight}px`,
                  maxWidth: zoom === "fit" ? "100%" : undefined,
                }}
                className={cn(zoom === "fit" ? "max-h-full" : "")}
              >
                <div
                  data-preview-viewport="true"
                  data-preview-width={viewport.width}
                  data-preview-height={viewport.height}
                  data-viewport-preset={viewport.kind}
                  data-zoom={zoom}
                  style={{
                    width: `${viewport.width}px`,
                    height: `${viewport.height}px`,
                    ...(zoomScale === 1
                      ? {}
                      : { transform: `scale(${zoomScale})`, transformOrigin: "top left" }),
                  }}
                  className="overflow-hidden rounded-sm border border-default bg-canvas shadow-[var(--atrium-shadow-panel)]"
                >
                  {renderFrame(selectedVariant, { grid: false, lazy: false })}
                </div>
              </div>
              <div
                role="separator"
                aria-orientation="vertical"
                aria-label={t("studio.viewport.resize")}
                aria-valuemin={VIEWPORT_BOUNDS.min}
                aria-valuemax={VIEWPORT_BOUNDS.max}
                aria-valuenow={viewport.width}
                tabIndex={0}
                data-preview-resizer="true"
                onKeyDown={handleResizeKeyDown}
                onPointerDown={handleResizePointerDown}
                className="absolute -right-1 top-0 h-full w-2 cursor-col-resize touch-none select-none rounded-sm bg-subtle outline-none transition-colors hover:bg-strong focus-visible:bg-strong focus-visible:ring-2 focus-visible:ring-focus-ring motion-reduce:transition-none"
              />
            </div>
          )}
        </div>
      </div>
    );
  };

  const renderGridStage = () => (
    <div
      data-compare-grid="true"
      className="min-h-0 flex-1 overflow-auto bg-canvas p-2"
    >
      <div className="grid gap-2 [grid-template-columns:repeat(auto-fit,minmax(260px,1fr))]">
        {roundVariants.map((variant) => {
          const isSelected = selectedVariant?.id === variant.id;
          const variantSourceRef =
            metadataString(variant.metadata, "source_ref") ?? selectedRound?.source_ref;
          const variantSourceCommit =
            variant.manifest?.source_commit ??
            metadataString(variant.metadata, "source_commit") ??
            selectedRound?.source_commit;
          return (
            <section
              key={variant.id}
              data-compare-card={variant.id}
              data-selected={isSelected ? "true" : "false"}
              data-card-source-ref={variantSourceRef ?? ""}
              className={cn(
                "flex min-w-0 flex-col overflow-hidden rounded-sm border bg-panel",
                isSelected ? "border-brand" : "border-subtle",
              )}
            >
              <button
                type="button"
                onClick={() => onSelectVariant(variant.id)}
                aria-label={t("studio.variants.select", { name: variant.name })}
                className="flex h-7 shrink-0 items-center justify-between gap-1 border-b border-subtle bg-panel-raised px-2 text-left text-xs text-primary hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
              >
                <span className="truncate font-medium">{variant.name}</span>
                <span className="shrink-0 font-mono text-xs text-muted">
                  {viewportSummary(variant.viewport)}
                </span>
              </button>
              <div
                data-grid-preview-width={viewport.width}
                data-grid-preview-height={viewport.height}
                className="relative h-[220px] w-full overflow-hidden bg-canvas"
              >
                {renderFrame(variant, { grid: true, lazy: true })}
              </div>
              <div className="flex items-center justify-between gap-1 border-t border-subtle bg-panel px-2 py-1">
                <Badge variant={variantStateBadge(variant.state)}>
                  {t(`studio.variant.state.${variant.state}` as const)}
                </Badge>
                <span
                  data-variant-card-source="true"
                  title={variantSourceCommit ?? undefined}
                  className="truncate font-mono text-xs text-muted"
                >
                  {variantSourceRef ?? (variantSourceCommit ? shortId(variantSourceCommit, 12) : "—")}
                </span>
                {isSelected ? (
                  <span className="text-xs font-medium text-brand">
                    {t("studio.media.preview")}
                  </span>
                ) : null}
              </div>
            </section>
          );
        })}
      </div>
    </div>
  );

  const renderToolbar = (inFullscreen = false) => (
    <div className="flex flex-col border-b border-subtle bg-toolbar">
      <div
        role="toolbar"
        aria-label={t("studio.compare.modeAria")}
        className="flex shrink-0 flex-wrap items-center gap-1.5 px-2 py-1"
      >
        <div className="flex items-center gap-1">
          <label htmlFor="studio-round-select" className="sr-only">
            {t("studio.round.selectLabel")}
          </label>
          <Select
            id="studio-round-select"
            aria-label={t("studio.round.selectLabel")}
            value={selectedRound?.id ?? ""}
            onChange={(event) => onSelectRound(event.target.value)}
            wrapperClassName="w-36"
            disabled={sortedRounds.length === 0}
          >
            {sortedRounds.map((round) => (
              <option key={round.id} value={round.id}>
                {t("studio.round.label", { number: round.round_number })} ·{" "}
                {t(`studio.round.state.${round.state}` as const)}
              </option>
            ))}
          </Select>
        </div>
        <div
          role="group"
          aria-label={t("studio.compare.modeAria")}
          className="inline-flex items-center gap-0.5 rounded-sm border border-subtle bg-panel p-0.5"
        >
          <Button
            variant={viewMode === "single" ? "secondary" : "ghost"}
            size="xs"
            aria-pressed={viewMode === "single"}
            data-compare-mode="single"
            onClick={() => setViewMode("single")}
            className="motion-reduce:transition-none"
          >
            <Square className="size-3" aria-hidden="true" />
            {t("studio.compare.single")}
          </Button>
          <Button
            variant={viewMode === "grid" ? "secondary" : "ghost"}
            size="xs"
            aria-pressed={viewMode === "grid"}
            data-compare-mode="grid"
            onClick={() => setViewMode("grid")}
            className="motion-reduce:transition-none"
          >
            <Grid2x2 className="size-3" aria-hidden="true" />
            {t("studio.compare.grid")}
          </Button>
        </div>
        <div
          role="group"
          aria-label={t("studio.media.aria")}
          className="inline-flex items-center gap-0.5 rounded-sm border border-subtle bg-panel p-0.5"
        >
          <Button
            variant={media === "preview" ? "secondary" : "ghost"}
            size="xs"
            aria-pressed={media === "preview"}
            data-media-mode="preview"
            onClick={() => setMedia("preview")}
            className="motion-reduce:transition-none"
          >
            <Monitor className="size-3" aria-hidden="true" />
            {t("studio.media.preview")}
          </Button>
          <Button
            variant={media === "screenshot" ? "secondary" : "ghost"}
            size="xs"
            aria-pressed={media === "screenshot"}
            data-media-mode="screenshot"
            onClick={() => setMedia("screenshot")}
            className="motion-reduce:transition-none"
          >
            <ImageIcon className="size-3" aria-hidden="true" />
            {t("studio.media.screenshot")}
          </Button>
        </div>
        <div className="ml-auto flex items-center gap-1.5">
          <label htmlFor="studio-zoom-select" className="sr-only">
            {t("studio.zoom.label")}
          </label>
          <Select
            id="studio-zoom-select"
            aria-label={t("studio.zoom.label")}
            value={zoom}
            onChange={(event) => setZoom(event.target.value as ZoomValue)}
            wrapperClassName="w-24"
          >
            <option value="fit">{t("studio.zoom.fit")}</option>
            <option value="100">{t("studio.zoom.100")}</option>
            <option value="75">{t("studio.zoom.75")}</option>
            <option value="50">{t("studio.zoom.50")}</option>
          </Select>
          {!inFullscreen ? (
            <Button
              ref={fullscreenTriggerRef}
              variant="secondary"
              size="sm"
              disabled={roundVariants.length === 0}
              onClick={() => setFullscreen(true)}
              data-fullscreen-trigger="true"
              aria-label={t("studio.compare.fullscreen")}
              className="motion-reduce:transition-none"
            >
              <Maximize2 className="size-3.5" aria-hidden="true" />
              {t("studio.compare.fullscreen")}
            </Button>
          ) : null}
        </div>
      </div>
      <div
        role="toolbar"
        aria-label={t("studio.viewport.aria")}
        className="flex shrink-0 flex-wrap items-center gap-1.5 border-t border-subtle px-2 py-1"
      >
        <div
          role="radiogroup"
          aria-label={t("studio.viewport.aria")}
          className="inline-flex items-center gap-0.5"
        >
          {presetOrder.map((preset) => {
            const checked = viewport.kind === preset;
            const label =
              preset === "variant"
                ? t("studio.viewport.variant")
                : t(`studio.viewport.${preset}` as const);
            const Icon =
              preset === "phone" ? Smartphone : preset === "tablet" ? Tablet : Monitor;
            return (
              <button
                key={preset}
                ref={(node) => {
                  presetRefs.current[preset] = node;
                }}
                type="button"
                role="radio"
                aria-checked={checked}
                aria-label={label}
                data-viewport-preset={preset}
                tabIndex={checked || (viewport.kind === "custom" && preset === "variant") ? 0 : -1}
                onClick={() => choosePreset(preset)}
                onKeyDown={(event) => handlePresetKeyDown(event, preset)}
                className={cn(
                  "inline-flex h-6 items-center gap-1 rounded-sm border px-1.5 text-xs transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring motion-reduce:transition-none",
                  checked
                    ? "border-default bg-selected text-primary"
                    : "border-transparent bg-transparent text-secondary hover:bg-hover hover:text-primary",
                )}
              >
                {preset === "variant" ? (
                  <Square className="size-3" aria-hidden="true" />
                ) : (
                  <Icon className="size-3" aria-hidden="true" />
                )}
                {label}
              </button>
            );
          })}
        </div>
        <span
          data-preview-dimensions="true"
          className="ml-1 rounded-sm border border-subtle bg-panel px-1.5 py-0.5 font-mono text-xs text-secondary"
        >
          {t("studio.viewport.dimensions", { width: viewport.width, height: viewport.height })}
        </span>
        <label className="ml-1 inline-flex items-center gap-1 text-xs text-muted">
          <span>{t("studio.viewport.widthLabel")}</span>
          <Input
            type="number"
            inputSize="sm"
            min={VIEWPORT_BOUNDS.min}
            max={VIEWPORT_BOUNDS.max}
            step={10}
            value={viewport.width}
            aria-label={t("studio.viewport.widthLabel")}
            data-viewport-width-input="true"
            onChange={(event) => {
              const next = Number(event.target.value);
              if (Number.isFinite(next)) setCustomWidth(next);
            }}
            className="w-20 font-mono"
          />
        </label>
        <span className="text-xs text-muted">
          {t("studio.viewport.heightLabel")}:{" "}
          <span className="font-mono text-secondary">{viewport.height}</span>
        </span>
      </div>
    </div>
  );

  const renderVariantStrip = () => (
    <div
      role="listbox"
      aria-label={t("studio.variants.aria")}
      data-variant-strip="true"
      className="flex shrink-0 items-stretch gap-1 overflow-x-auto border-b border-subtle bg-panel px-1.5 py-1"
    >
      {roundVariants.length === 0 ? (
        <span className="px-1 py-1 text-xs text-muted">{t("studio.variants.empty")}</span>
      ) : (
        <span data-variants-count={roundVariants.length} className="sr-only">
          {t("studio.variants.count", { count: roundVariants.length })}
        </span>
      )}
      {roundVariants.length === 0 ? null : (
        roundVariants.map((variant, index) => {
          const selected = selectedVariant?.id === variant.id;
          return (
            <button
              key={variant.id}
              ref={(node) => {
                variantRefs.current[variant.id] = node;
              }}
              type="button"
              role="option"
              aria-selected={selected}
              aria-label={t("studio.variants.select", { name: variant.name })}
              data-variant-id={variant.id}
              data-variant-state={variant.state}
              data-variant-selected={selected ? "true" : "false"}
              tabIndex={selected ? 0 : -1}
              onClick={() => onSelectVariant(variant.id)}
              onKeyDown={(event) => handleVariantKeyDown(event, index)}
              className={cn(
                "flex min-w-[9.5rem] shrink-0 flex-col gap-0.5 rounded-sm border px-1.5 py-1 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring motion-reduce:transition-none",
                selected
                  ? "border-brand bg-selected text-primary"
                  : "border-subtle bg-panel-raised text-secondary hover:bg-hover hover:text-primary",
              )}
            >
              <span className="flex items-center justify-between gap-1">
                <span className="truncate text-xs font-medium">{variant.name}</span>
                {variant.warnings.length > 0 ? (
                  <Wrench className="size-3 shrink-0 text-warning" aria-hidden="true" />
                ) : null}
              </span>
              <span className="flex items-center gap-1 text-xs text-muted">
                <span className="font-mono">{viewportSummary(variant.viewport)}</span>
                <Badge variant={variantStateBadge(variant.state)} className="px-1 py-0 text-[9px]">
                  {t(`studio.variant.state.${variant.state}` as const)}
                </Badge>
              </span>
            </button>
          );
        })
      )}
    </div>
  );

  const renderStage = () => {
    if (roundVariants.length === 0) {
      const generating =
        study.state === "generating" ||
        study.generation_state === "queued" ||
        study.generation_state === "running";
      const failed = study.state === "generation_failed" || study.generation_state === "failed";
      const startFromBrief = canGenerateFromBrief(study, permissions);
      return (
        <div
          data-variant-stage="empty"
          data-variant-generating={generating ? "true" : "false"}
          role="status"
          aria-live="polite"
          className="flex min-h-0 flex-1 items-center justify-center bg-canvas p-6"
        >
          <div className="grid max-w-sm justify-items-center gap-2 rounded-md border border-dashed border-default bg-panel p-4 text-center">
            <p className="text-xs font-medium text-primary">{t("studio.variants.empty")}</p>
            <p className="text-xs text-secondary">
              {generating
                ? t("studio.variants.generatingHint")
                : startFromBrief ? t("studio.variants.generateHint")
                : failed ? t("studio.variants.failedHint") : t("studio.variants.emptyHint")}
            </p>
            {onOpenRender && !generating && !failed && !startFromBrief ? (
              <Button
                variant="secondary"
                size="xs"
                onClick={onOpenRender}
                className="motion-reduce:transition-none"
              >
                {t("studio.render.request")}
              </Button>
            ) : null}
          </div>
        </div>
      );
    }
    return viewMode === "grid" ? renderGridStage() : renderSingleStage();
  };

  return (
    <div
      data-variant-stage-root="true"
      data-view-mode={viewMode}
      data-media-mode={media}
      className="flex min-h-0 min-w-0 flex-1 flex-col"
    >
      {renderToolbar()}
      {renderVariantStrip()}
      {renderStage()}

      <Dialog open={fullscreen} onOpenChange={setFullscreen}>
        <DialogContent
          showCloseButton={false}
          className="left-0 top-0 h-screen w-screen max-w-none translate-x-0 translate-y-0 gap-0 rounded-none border-0 bg-window p-0"
          data-studio-fullscreen="true"
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            fullscreenTriggerRef.current?.focus();
          }}
        >
          <DialogTitle className="sr-only">
            {viewMode === "grid"
              ? t("studio.compare.gridTitle")
              : t("studio.compare.fullscreenTitle", {
                  name: selectedVariant?.name ?? "",
                })}
          </DialogTitle>
          <div className="flex h-full min-h-0 flex-col">
            <div className="flex h-8 shrink-0 items-center justify-between gap-2 border-b border-subtle bg-panel-raised px-2">
              <span className="truncate text-xs font-semibold text-primary">
                {viewMode === "grid"
                  ? t("studio.compare.gridTitle")
                  : t("studio.compare.fullscreenTitle", {
                      name: selectedVariant?.name ?? "",
                    })}
              </span>
              <Button
                variant="secondary"
                size="xs"
                onClick={() => setFullscreen(false)}
                data-fullscreen-exit="true"
                className="motion-reduce:transition-none"
              >
                {t("studio.compare.exitFullscreen")}
              </Button>
            </div>
            <div className="flex min-h-0 min-w-0 flex-1 flex-col">
              {renderToolbar(true)}
              {renderVariantStrip()}
              {renderStage()}
            </div>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  );
}

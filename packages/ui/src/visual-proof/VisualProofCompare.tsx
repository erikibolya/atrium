import * as React from "react";
import { AlertTriangle, Check, Image as ImageIcon, RotateCcw } from "lucide-react";
import { Badge } from "../components/badge";
import { Button } from "../components/button";
import { cn } from "../lib/cn";
import {
  formatVisualProofLabel,
  visualProofLabels,
  type VisualProofLabelKey,
} from "./labels";
import type {
  VisualProofAnnotation,
  VisualProofArtifactKind,
  VisualProofArtifactView,
  VisualProofCompareView,
  VisualProofLocale,
  VisualProofRoundKind,
  VisualProofRoundView,
} from "./types";

const SAFE_HEX_COLOR = /^#[0-9a-fA-F]{6}$/;

function safeAnnotationColor(color: string | undefined): string {
  return color && SAFE_HEX_COLOR.test(color) ? color : "var(--atrium-annotation-teal)";
}

function withAlpha(color: string): string {
  return SAFE_HEX_COLOR.test(color) ? `${color}22` : "transparent";
}

function clamp01(value: number | undefined): number {
  if (value === undefined || !Number.isFinite(value)) return 0;
  return Math.min(1, Math.max(0, value));
}

function percent(value: number | undefined): string {
  return `${Number((clamp01(value) * 100).toFixed(4))}%`;
}

function svgCoord(value: number | undefined): number {
  return Number((clamp01(value) * 100).toFixed(4));
}

function kindLabel(kind: VisualProofRoundKind, labels: Record<VisualProofLabelKey, string>): string {
  switch (kind) {
    case "intake":
      return labels.kindIntake;
    case "proof":
      return labels.kindProof;
    case "revision":
      return labels.kindRevision;
  }
}

function artifactKindLabel(kind: VisualProofArtifactKind): string {
  switch (kind) {
    case "annotated_png":
      return "annotated PNG";
    case "screenshot":
      return "screenshot";
    case "video":
      return "video";
    case "contact_sheet":
      return "contact sheet";
    case "trace":
      return "trace";
    case "manifest":
      return "manifest";
  }
}

function isVisualArtifact(kind: VisualProofArtifactKind): boolean {
  return (
    kind === "screenshot" ||
    kind === "annotated_png" ||
    kind === "contact_sheet" ||
    kind === "video"
  );
}

function primaryArtifact(
  artifacts: VisualProofArtifactView[],
): VisualProofArtifactView | undefined {
  return artifacts.find((artifact) => isVisualArtifact(artifact.kind));
}

function annotationTimeLabel(
  annotation: VisualProofAnnotation,
  labels: Record<VisualProofLabelKey, string>,
): string | null {
  const time = annotation.time;
  if (!time) return null;
  if (typeof time.at_ms === "number") {
    return formatVisualProofLabel(labels.timecode, { ms: time.at_ms });
  }
  if (typeof time.start_ms === "number" && typeof time.end_ms === "number") {
    return formatVisualProofLabel(labels.rangeTimecode, {
      start: time.start_ms,
      end: time.end_ms,
    });
  }
  return null;
}

function AnnotationShape({ annotation }: { annotation: VisualProofAnnotation }) {
  const color = safeAnnotationColor(annotation.style?.color);
  const opacity = Number.isFinite(annotation.style?.opacity)
    ? Math.min(1, Math.max(0, annotation.style.opacity))
    : 1;
  const strokeWidth = Math.min(
    6,
    Math.max(1, (Number(annotation.style?.stroke_width) || 0.003) * 300),
  );
  switch (annotation.type) {
    case "rectangle":
    case "ellipse":
      return (
        <div
          data-annotation-id={annotation.id}
          data-shape-type={annotation.type}
          className={cn(
            "absolute border-2",
            annotation.type === "ellipse" && "rounded-full",
          )}
          style={{
            left: percent(annotation.x),
            top: percent(annotation.y),
            width: percent(annotation.width),
            height: percent(annotation.height),
            borderColor: color,
            backgroundColor: withAlpha(color),
            opacity,
          }}
        />
      );
    case "pin":
      return (
        <div
          data-annotation-id={annotation.id}
          data-shape-type="pin"
          data-pin-number={annotation.number}
          className="absolute flex h-5 w-5 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full border-2 bg-panel text-xs font-semibold"
          style={{
            left: percent(annotation.x),
            top: percent(annotation.y),
            borderColor: color,
            color,
            opacity,
          }}
        >
          {annotation.number ?? "?"}
        </div>
      );
    case "arrow": {
      const from = annotation.from ?? { x: 0, y: 0 };
      const to = annotation.to ?? { x: 0, y: 0 };
      return (
        <svg
          className="pointer-events-none absolute inset-0 h-full w-full"
          viewBox="0 0 100 100"
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          <line
            data-annotation-id={annotation.id}
            data-shape-type="arrow"
            x1={svgCoord(from.x)}
            y1={svgCoord(from.y)}
            x2={svgCoord(to.x)}
            y2={svgCoord(to.y)}
            stroke={color}
            strokeWidth={strokeWidth}
            strokeLinecap="round"
            vectorEffect="non-scaling-stroke"
            opacity={opacity}
          />
        </svg>
      );
    }
    case "freehand": {
      const points = annotation.points ?? [];
      if (points.length < 2) return null;
      const list = points
        .map((point) => `${svgCoord(point.x)},${svgCoord(point.y)}`)
        .join(" ");
      const Tag = annotation.closed ? "polygon" : "polyline";
      return (
        <svg
          className="pointer-events-none absolute inset-0 h-full w-full"
          viewBox="0 0 100 100"
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          <Tag
            data-annotation-id={annotation.id}
            data-shape-type="freehand"
            points={list}
            fill="none"
            stroke={color}
            strokeWidth={strokeWidth}
            strokeLinecap="round"
            strokeLinejoin="round"
            vectorEffect="non-scaling-stroke"
            opacity={opacity}
          />
        </svg>
      );
    }
  }
}

function AnnotationOverlay({
  annotations,
  show,
  label,
  testId,
}: {
  annotations: VisualProofAnnotation[];
  show: boolean;
  label: string;
  testId: string;
}) {
  if (!show || annotations.length === 0) return null;
  return (
    <div
      data-testid={testId}
      role="img"
      aria-label={label}
      className="pointer-events-none absolute inset-0"
    >
      {annotations.map((annotation) => (
        <AnnotationShape key={annotation.id} annotation={annotation} />
      ))}
    </div>
  );
}

function AnnotationList({
  title,
  annotations,
  labels,
  emptyText,
}: {
  title: string;
  annotations: VisualProofAnnotation[];
  labels: Record<VisualProofLabelKey, string>;
  emptyText: string;
}) {
  return (
    <div className="min-w-0" data-slot="visual-proof-annotation-list">
      <h4 className="mb-1 text-xs font-semibold uppercase tracking-wide text-secondary">
        {title}
      </h4>
      {annotations.length === 0 ? (
        <p className="text-xs text-muted">{emptyText}</p>
      ) : (
        <ul className="space-y-1.5">
          {annotations.map((annotation, index) => {
            const time = annotationTimeLabel(annotation, labels);
            const label = formatVisualProofLabel(labels.annotationLabel, { index: index + 1 });
            const note = annotation.note?.trim() ? annotation.note : labels.noNote;
            return (
              <li
                key={annotation.id}
                data-annotation-list-id={annotation.id}
                className="rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-xs text-primary"
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="font-medium">
                    {label} · {annotation.type}
                    {annotation.type === "pin" && annotation.number !== undefined
                      ? ` #${annotation.number}`
                      : ""}
                  </span>
                  {time ? <span className="shrink-0 font-mono text-muted">{time}</span> : null}
                </div>
                <p className="mt-0.5 whitespace-pre-wrap break-words text-secondary">{note}</p>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

function ArtifactLinks({
  artifacts,
  artifactUrl,
  labels,
}: {
  artifacts: VisualProofArtifactView[];
  artifactUrl: (artifactId: string) => string;
  labels: Record<VisualProofLabelKey, string>;
}) {
  if (artifacts.length === 0) return null;
  return (
    <ul className="flex flex-wrap gap-x-3 gap-y-1 text-xs" aria-label={labels.artifactsLabel}>
      {artifacts.map((artifact) => {
        const label = formatVisualProofLabel(labels.artifactLabel, {
          kind: artifactKindLabel(artifact.kind),
        });
        const filename = artifact.filename || label;
        if (!artifact.available) {
          return (
            <li key={`${artifact.kind}-${artifact.artifact_id}`} className="text-muted">
              {filename}: {labels.artifactUnavailable}
            </li>
          );
        }
        return (
          <li key={`${artifact.kind}-${artifact.artifact_id}`}>
            <a
              href={artifactUrl(artifact.artifact_id)}
              target="_blank"
              rel="noreferrer"
              className="text-link underline-offset-2 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
            >
              {formatVisualProofLabel(labels.downloadArtifact, { filename })}
            </a>
          </li>
        );
      })}
    </ul>
  );
}

function MediaPane({
  side,
  title,
  summary,
  annotations,
  artifacts,
  showAnnotations,
  artifactUrl,
  labels,
  selectedRound,
}: {
  side: "original" | "proof";
  title: string;
  summary?: string | null;
  annotations: VisualProofAnnotation[];
  artifacts: VisualProofArtifactView[];
  showAnnotations: boolean;
  artifactUrl: (artifactId: string) => string;
  labels: Record<VisualProofLabelKey, string>;
  selectedRound?: VisualProofRoundView | null;
}) {
  const primary = primaryArtifact(artifacts);
  const stageLabel = side === "original" ? labels.originalStage : labels.proofStage;
  const testId = `${side}-pane`;
  return (
    <section
      data-testid={testId}
      data-slot="visual-proof-pane"
      className="flex min-w-0 flex-col gap-2 rounded-md border border-subtle bg-panel p-2"
      aria-label={title}
    >
      <header className="flex items-center justify-between gap-2">
        <h3 className="truncate text-sm font-semibold text-primary">{title}</h3>
        {selectedRound ? (
          <Badge variant="neutral">
            {formatVisualProofLabel(labels.roundOption, {
              number: selectedRound.round_number,
              kind: kindLabel(selectedRound.kind, labels),
            })}
          </Badge>
        ) : null}
      </header>
      {summary ? (
        <p className="whitespace-pre-wrap break-words text-xs text-secondary">{summary}</p>
      ) : null}
      <div
        data-testid={`${side}-stage`}
        className="relative mx-auto flex aspect-video w-full items-center justify-center overflow-hidden rounded-sm border border-subtle bg-canvas"
        style={
          primary?.width && primary?.height
            ? { aspectRatio: `${primary.width} / ${primary.height}` }
            : undefined
        }
      >
        {!selectedRound && side === "proof" ? (
          <p className="p-4 text-center text-xs text-muted">{labels.noProofRound}</p>
        ) : !primary ? (
          <p className="flex items-center gap-1.5 p-4 text-center text-xs text-muted">
            <ImageIcon className="size-3.5" aria-hidden="true" />
            {labels.noArtifacts}
          </p>
        ) : !primary.available ? (
          <p
            role="status"
            className="flex items-center gap-1.5 p-4 text-center text-xs text-warning"
          >
            <AlertTriangle className="size-3.5" aria-hidden="true" />
            {labels.artifactUnavailable}
          </p>
        ) : primary.kind === "video" ? (
          <video
            data-testid={`${side}-video`}
            className="h-full w-full bg-canvas object-contain"
            controls
            preload="metadata"
            aria-label={formatVisualProofLabel(labels.artifactLabel, { kind: "video" })}
          >
            <source src={artifactUrl(primary.artifact_id)} type={primary.mime} />
          </video>
        ) : (
          <img
            data-testid={`${side}-image`}
            className="h-full w-full bg-canvas object-contain"
            src={artifactUrl(primary.artifact_id)}
            alt={primary.filename || stageLabel}
            loading="lazy"
          />
        )}
        <AnnotationOverlay
          annotations={annotations}
          show={showAnnotations && Boolean(primary?.available) && isVisualArtifact(primary?.kind ?? "trace")}
          label={stageLabel}
          testId={`${side}-overlay`}
        />
      </div>
      <ArtifactLinks artifacts={artifacts} artifactUrl={artifactUrl} labels={labels} />
    </section>
  );
}

function verifyStatus(
  view: VisualProofCompareView,
  labels: Record<VisualProofLabelKey, string>,
): { text: string; variant: "success" | "danger" | "neutral" } {
  const verify = view.verify;
  if (!verify) return { text: labels.verifyNotRecorded, variant: "neutral" };
  if (verify.passed) return { text: labels.verifyPassed, variant: "success" };
  return { text: labels.verifyFailed, variant: "danger" };
}

function reviewStatus(
  view: VisualProofCompareView,
  labels: Record<VisualProofLabelKey, string>,
): { text: string; variant: "success" | "danger" | "warning" | "neutral" } {
  if (view.review?.awaiting_human) {
    return { text: labels.reviewAwaiting, variant: "warning" };
  }
  const decision = view.latest_review_decision ?? view.review?.latest_decision ?? null;
  const verdict = decision?.verdict ?? view.review?.reviewer_verdict ?? null;
  switch (verdict) {
    case "approve":
      return { text: labels.reviewApproved, variant: "success" };
    case "reject":
      return { text: labels.reviewRejected, variant: "danger" };
    case "request_changes":
      return { text: labels.reviewChanges, variant: "warning" };
    default:
      return { text: labels.reviewNotRecorded, variant: "neutral" };
  }
}

/** Props accepted by {@link VisualProofCompare}. */
export interface VisualProofCompareProps {
  /** Preloaded compare view from `GET /api/v1/tasks/{task_id}/visual-proof`. */
  view?: VisualProofCompareView | null;
  /** Task id used to fetch the compare view when `view` is not supplied. */
  taskId?: string;
  /** Project id (used when fetching). */
  projectId?: string;
  /** Locale for built-in EN/CS labels. */
  locale?: VisualProofLocale;
  /** Partial label overrides (for host-app catalogs). */
  labels?: Partial<Record<VisualProofLabelKey, string>>;
  /** Explicit loading flag (overrides internal fetch loading state). */
  loading?: boolean;
  /** Explicit error message (overrides internal fetch error state). */
  error?: string | null;
  /** Retry callback for the error state. */
  onRetry?: () => void;
  /** Injected compare loader (for desktop authenticated transport or tests). */
  loadCompare?: (
    taskId: string,
    projectId?: string,
  ) => Promise<VisualProofCompareView>;
  /** Optional fetch implementation used by the default loader. */
  fetcher?: typeof fetch;
  /** API base path (default `/api/v1`). */
  apiBasePath?: string;
  /** Resolves an authenticated artifact URL (default `/api/v1/artifacts/{id}`). */
  artifactUrl?: (artifactId: string) => string;
  /** Human acknowledgement handler; never merges or changes verify/review state. */
  onConfirm?: (roundId: string, note?: string) => Promise<void> | void;
  /** Optional open-task callback. */
  onOpenTask?: (taskId: string, projectId?: string) => void;
  className?: string;
  /** Accepted for direct injection into the P6-04 Studio visual-proof slot. */
  studyId?: string;
  /** Accepted for direct injection into the P6-04 Studio visual-proof slot. */
  variantId?: string;
  /** Studio implementation task fallback when `taskId` is omitted. */
  implementationTaskId?: string;
}

/**
 * Shared visual proof comparison component (P5-06).
 *
 * Shows original intake annotations beside the latest proof round (or a selected round from the
 * history), with side-by-side/slider comparison, annotation overlay toggle, plain-text notes,
 * verify/review/needs-attention status and an acknowledgement-only confirmation control. It never
 * renders artifact HTML/scripts, never uses raw colors and never implies merge approval.
 */
export function VisualProofCompare({
  view,
  taskId,
  projectId,
  locale = "en",
  labels: labelOverrides,
  loading,
  error,
  onRetry,
  loadCompare,
  fetcher,
  apiBasePath = "/api/v1",
  artifactUrl,
  onConfirm,
  onOpenTask,
  className,
  implementationTaskId,
}: VisualProofCompareProps) {
  const baseLabels = visualProofLabels(locale);
  const labels = React.useMemo(
    () => ({ ...baseLabels, ...(labelOverrides ?? {}) }) as Record<VisualProofLabelKey, string>,
    [baseLabels, labelOverrides],
  );
  const effectiveTaskId = taskId ?? implementationTaskId;
  const resolveArtifactUrl = React.useMemo(
    () => artifactUrl ?? ((artifactId: string) => `${apiBasePath}/artifacts/${artifactId}`),
    [artifactUrl, apiBasePath],
  );
  const [loadedView, setLoadedView] = React.useState<VisualProofCompareView | null>(null);
  const [internalLoading, setInternalLoading] = React.useState(false);
  const [internalError, setInternalError] = React.useState<string | null>(null);
  const [reloadToken, setReloadToken] = React.useState(0);
  const [showAnnotations, setShowAnnotations] = React.useState(true);
  const [compareMode, setCompareMode] = React.useState<"side" | "slider">("side");
  const [sliderPosition, setSliderPosition] = React.useState(50);
  const [confirmNote, setConfirmNote] = React.useState("");
  const [confirming, setConfirming] = React.useState(false);
  const [confirmError, setConfirmError] = React.useState<string | null>(null);
  const [acknowledgedRoundId, setAcknowledgedRoundId] = React.useState<string | null>(null);
  const [selectedRoundId, setSelectedRoundId] = React.useState<string>("");

  React.useEffect(() => {
    if (view !== undefined) return;
    if (!effectiveTaskId) return;
    let cancelled = false;
    setInternalLoading(true);
    setInternalError(null);
    const run = async () => {
      try {
        let result: VisualProofCompareView;
        if (loadCompare) {
          result = await loadCompare(effectiveTaskId, projectId);
        } else {
          const fetchImpl = fetcher ?? fetch;
          const response = await fetchImpl(
            `${apiBasePath}/tasks/${encodeURIComponent(effectiveTaskId)}/visual-proof`,
            {
              method: "GET",
              credentials: "include",
              headers: { Accept: "application/json" },
            },
          );
          if (!response.ok) {
            throw new Error(`HTTP ${response.status}`);
          }
          result = (await response.json()) as VisualProofCompareView;
        }
        if (!cancelled) setLoadedView(result);
      } catch {
        if (!cancelled) {
          setInternalError(labels.errorTitle);
        }
      } finally {
        if (!cancelled) setInternalLoading(false);
      }
    };
    void run();
    return () => {
      cancelled = true;
    };
  }, [
    view,
    effectiveTaskId,
    projectId,
    loadCompare,
    fetcher,
    apiBasePath,
    labels.errorTitle,
    reloadToken,
  ]);

  const currentView = view !== undefined ? view : loadedView;
  const isLoading = loading ?? (currentView === null && internalLoading);
  const shownError = error ?? (view !== undefined ? null : internalError);

  const rounds = React.useMemo(() => currentView?.rounds ?? [], [currentView]);
  const defaultRoundId =
    currentView?.latest_proof_round?.id ??
    currentView?.rounds?.find((round) => round.is_latest_proof)?.id ??
    rounds[rounds.length - 1]?.id ??
    "";
  const roundIdsKey = rounds.map((round) => round.id).join(",");
  React.useEffect(() => {
    if (!selectedRoundId || !rounds.some((round) => round.id === selectedRoundId)) {
      setSelectedRoundId(defaultRoundId);
    }
  }, [defaultRoundId, roundIdsKey, rounds, selectedRoundId]);

  const selectedRound = React.useMemo(() => {
    const found = rounds.find((round) => round.id === selectedRoundId);
    if (found) return found;
    if (currentView?.latest_proof_round) {
      return {
        ...currentView.latest_proof_round,
        annotations:
          currentView.latest_proof_round.annotations ?? currentView.proof_annotations ?? [],
        artifact_details:
          currentView.latest_proof_round.artifact_details ?? currentView.proof_artifacts ?? [],
        is_latest_proof: true,
      } satisfies VisualProofRoundView;
    }
    return null;
  }, [currentView, rounds, selectedRoundId]);

  const originalArtifacts = React.useMemo(() => {
    const list = currentView?.original_artifacts ?? currentView?.original_round?.artifact_details ?? [];
    if (list.length > 0) return list;
    const mediaId = currentView?.original_capture?.media?.artifact_id;
    if (mediaId) {
      return [
        {
          kind: "screenshot" as const,
          artifact_id: mediaId,
          sha256: "",
          filename: "capture",
          mime: currentView?.original_capture?.media?.mime ?? "image/png",
          size_bytes: 0,
          available: true,
        },
      ];
    }
    return [];
  }, [currentView]);

  const proofArtifacts = React.useMemo(() => {
    if (selectedRound?.artifact_details && selectedRound.artifact_details.length > 0) {
      return selectedRound.artifact_details;
    }
    if (
      selectedRound &&
      (!currentView?.latest_proof_round ||
        selectedRound.id === currentView.latest_proof_round.id)
    ) {
      return currentView?.proof_artifacts ?? [];
    }
    return [];
  }, [currentView, selectedRound]);

  const originalAnnotations = React.useMemo(
    () =>
      currentView?.original_annotations ??
      currentView?.original_round?.annotations ??
      currentView?.original_capture?.annotations ??
      [],
    [currentView],
  );
  const proofAnnotations = React.useMemo(() => {
    if (selectedRound?.annotations) return selectedRound.annotations;
    if (
      !selectedRound ||
      !currentView?.latest_proof_round ||
      selectedRound.id === currentView.latest_proof_round.id
    ) {
      return currentView?.proof_annotations ?? [];
    }
    return [];
  }, [currentView, selectedRound]);

  const latestProofId =
    currentView?.latest_proof_round?.id ??
    currentView?.rounds?.find((round) => round.is_latest_proof)?.id ??
    null;
  const latestProofConfirmed = Boolean(
    currentView?.latest_proof_confirmed ||
      (latestProofId !== null && acknowledgedRoundId === latestProofId),
  );
  const confirmDisabledReason = !latestProofId
    ? labels.noProofRound
    : !currentView?.latest_proof_is_latest_round
      ? labels.confirmUnavailable
      : latestProofConfirmed
        ? labels.confirmed
        : !onConfirm
          ? labels.confirmUnavailable
          : null;

  const onConfirmClick = async () => {
    if (!latestProofId || !onConfirm || confirmDisabledReason) return;
    setConfirming(true);
    setConfirmError(null);
    try {
      const trimmed = confirmNote.trim();
      await onConfirm(latestProofId, trimmed.length > 0 ? trimmed : undefined);
      setAcknowledgedRoundId(latestProofId);
    } catch {
      setConfirmError(labels.confirmFailed);
    } finally {
      setConfirming(false);
    }
  };

  const retryHandler = () => {
    if (onRetry) {
      onRetry();
    } else {
      setReloadToken((token) => token + 1);
    }
  };

  if (isLoading) {
    return (
      <div
        data-slot="visual-proof-compare"
        role="status"
        className={cn(
          "flex flex-col gap-2 rounded-md border border-subtle bg-panel p-4 text-sm text-secondary",
          className,
        )}
      >
        <p>{labels.loading}</p>
      </div>
    );
  }

  if (shownError) {
    return (
      <div
        data-slot="visual-proof-compare"
        role="alert"
        className={cn(
          "flex flex-col items-start gap-2 rounded-md border border-danger-border bg-danger-bg p-4 text-sm text-danger",
          className,
        )}
      >
        <h2 className="text-sm font-semibold">{labels.errorTitle}</h2>
        <p className="text-xs">{shownError}</p>
        <Button variant="secondary" size="sm" onClick={retryHandler}>
          <RotateCcw className="size-3.5" aria-hidden="true" />
          {labels.retry}
        </Button>
      </div>
    );
  }

  if (!currentView) {
    return (
      <div
        data-slot="visual-proof-compare"
        className={cn(
          "flex flex-col gap-2 rounded-md border border-subtle bg-panel p-4 text-sm text-secondary",
          className,
        )}
      >
        <h2 className="text-sm font-semibold text-primary">{labels.emptyTitle}</h2>
        <p className="text-xs text-muted">{labels.emptyBody}</p>
      </div>
    );
  }

  const hasRounds = rounds.length > 0 || Boolean(currentView.original_round || currentView.latest_proof_round);
  if (!hasRounds && !currentView.has_original && !currentView.has_proof) {
    return (
      <div
        data-slot="visual-proof-compare"
        className={cn(
          "flex flex-col gap-2 rounded-md border border-subtle bg-panel p-4 text-sm text-secondary",
          className,
        )}
      >
        <h2 className="text-sm font-semibold text-primary">{labels.emptyTitle}</h2>
        <p className="text-xs text-muted">{labels.emptyBody}</p>
      </div>
    );
  }

  const verify = verifyStatus(currentView, labels);
  const review = reviewStatus(currentView, labels);
  const originalSummary = currentView.original_round?.summary ?? null;
  const proofSummary = selectedRound?.summary ?? null;
  const hasCompleteSliderPair =
    compareMode === "slider" &&
    Boolean(primaryArtifact(originalArtifacts)) &&
    Boolean(primaryArtifact(proofArtifacts));
  const selectedRoundAnnotations = proofAnnotations;
  const selectedIsLatestProof = Boolean(
    selectedRound &&
      (selectedRound.is_latest_proof ||
        selectedRound.id === currentView.latest_proof_round?.id),
  );
  const proofPaneTitle = selectedRound && !selectedIsLatestProof
    ? labels.selectedRound
    : labels.proof;

  return (
    <div
      data-slot="visual-proof-compare"
      data-locale={locale}
      className={cn(
        "flex min-w-0 flex-col gap-3 rounded-md border border-subtle bg-window p-3 text-primary",
        className,
      )}
    >
      <header className="flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0">
          <h2 className="text-base font-semibold text-primary">{labels.title}</h2>
          <p className="truncate text-xs text-secondary">{currentView.task.title}</p>
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          <Badge variant="info">{labels.evidenceOnly}</Badge>
          <Badge variant={verify.variant}>
            {labels.verify}: {verify.text}
          </Badge>
          <Badge variant={review.variant}>
            {labels.review}: {review.text}
          </Badge>
          {currentView.latest_proof_confirmed || latestProofConfirmed ? (
            <Badge variant="success">
              <Check className="size-3" aria-hidden="true" />
              {labels.confirmed}
            </Badge>
          ) : null}
        </div>
      </header>

      <div className="flex flex-wrap items-center gap-3 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5">
        <label className="flex items-center gap-1.5 text-xs text-primary">
          <span>{labels.roundHistory}</span>
          <select
            data-testid="proof-round-select"
            aria-label={labels.roundHistory}
            value={selectedRoundId}
            onChange={(event) => setSelectedRoundId(event.target.value)}
            className="h-6 rounded-sm border border-default bg-input px-1.5 text-xs text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
          >
            {rounds.map((round) => (
              <option key={round.id} value={round.id}>
                {formatVisualProofLabel(labels.roundOption, {
                  number: round.round_number,
                  kind: kindLabel(round.kind, labels),
                })}
              </option>
            ))}
          </select>
        </label>
        <label className="flex items-center gap-1.5 text-xs text-primary">
          <input
            type="checkbox"
            data-testid="annotation-overlay-toggle"
            checked={showAnnotations}
            onChange={(event) => setShowAnnotations(event.target.checked)}
            className="size-3.5 accent-brand focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
          />
          <span>{labels.overlayToggle}</span>
        </label>
        <div role="group" aria-label={labels.modeLabel} className="flex items-center gap-1">
          <Button
            variant={compareMode === "side" ? "primary" : "secondary"}
            size="xs"
            aria-pressed={compareMode === "side"}
            onClick={() => setCompareMode("side")}
          >
            {labels.modeSideBySide}
          </Button>
          <Button
            variant={compareMode === "slider" ? "primary" : "secondary"}
            size="xs"
            aria-pressed={compareMode === "slider"}
            onClick={() => setCompareMode("slider")}
          >
            {labels.modeSlider}
          </Button>
        </div>
        {currentView.needs_attention && currentView.needs_attention.length > 0 ? (
          <div className="flex flex-wrap items-center gap-1">
            <span className="text-xs text-muted">{labels.needsAttention}:</span>
            {currentView.needs_attention.map((reason) => (
              <Badge key={reason} variant="warning">
                {reason}
              </Badge>
            ))}
          </div>
        ) : null}
      </div>

      {hasCompleteSliderPair ? (
        <div className="flex flex-col gap-2" data-testid="proof-slider">
          <div className="relative mx-auto w-full overflow-hidden rounded-sm border border-subtle bg-canvas">
            <div
              className="absolute inset-0"
              data-testid="slider-original-layer"
              aria-hidden="true"
            >
              <MediaPane
                side="original"
                title={labels.original}
                summary={originalSummary}
                annotations={originalAnnotations}
                artifacts={originalArtifacts}
                showAnnotations={showAnnotations}
                artifactUrl={resolveArtifactUrl}
                labels={labels}
                selectedRound={currentView.original_round ?? null}
              />
            </div>
            <div
              className="relative"
              data-testid="slider-proof-layer"
              style={{ clipPath: `inset(0 0 0 ${sliderPosition}%)` }}
            >
              <MediaPane
                side="proof"
                title={proofPaneTitle}
                summary={proofSummary}
                annotations={selectedRoundAnnotations}
                artifacts={proofArtifacts}
                showAnnotations={showAnnotations}
                artifactUrl={resolveArtifactUrl}
                labels={labels}
                selectedRound={selectedRound}
              />
            </div>
          </div>
          <label className="flex items-center gap-2 text-xs text-secondary">
            <span>{labels.sliderLabel}</span>
            <input
              type="range"
              min={0}
              max={100}
              value={sliderPosition}
              aria-label={labels.sliderLabel}
              onChange={(event) => setSliderPosition(Number(event.target.value))}
              className="w-full accent-brand focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
            />
            <span className="w-9 text-right font-mono">{sliderPosition}%</span>
          </label>
        </div>
      ) : (
        <div className="grid gap-3 md:grid-cols-2">
          <MediaPane
            side="original"
            title={labels.original}
            summary={originalSummary}
            annotations={originalAnnotations}
            artifacts={originalArtifacts}
            showAnnotations={showAnnotations}
            artifactUrl={resolveArtifactUrl}
            labels={labels}
            selectedRound={currentView.original_round ?? null}
          />
          <MediaPane
            side="proof"
            title={proofPaneTitle}
            summary={proofSummary}
            annotations={selectedRoundAnnotations}
            artifacts={proofArtifacts}
            showAnnotations={showAnnotations}
            artifactUrl={resolveArtifactUrl}
            labels={labels}
            selectedRound={selectedRound}
          />
        </div>
      )}

      <section
        data-testid="notes-panel"
        aria-label={labels.notes}
        className="flex flex-col gap-2 rounded-md border border-subtle bg-panel p-2"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-sm font-semibold text-primary">{labels.notes}</h3>
          <span className="text-xs text-muted">
            {formatVisualProofLabel(labels.annotationCount, {
              count: originalAnnotations.length + selectedRoundAnnotations.length,
            })}
          </span>
        </div>
        <div className="grid gap-3 md:grid-cols-2">
          <AnnotationList
            title={labels.originalNotes}
            annotations={originalAnnotations}
            labels={labels}
            emptyText={labels.noNotes}
          />
          <AnnotationList
            title={labels.proofNotes}
            annotations={selectedRoundAnnotations}
            labels={labels}
            emptyText={labels.noNotes}
          />
        </div>
        <div className="border-t border-subtle pt-2 text-xs text-secondary">
          <p>
            {formatVisualProofLabel(labels.diffSummary, {
              original: currentView.annotation_diff.original_count,
              proof: currentView.annotation_diff.proof_count,
            })}
          </p>
          {currentView.annotation_diff.added_notes.length > 0 ? (
            <p className="mt-1 break-words">
              <span className="font-medium text-primary">{labels.diffAdded}: </span>
              {currentView.annotation_diff.added_notes.join(" · ")}
            </p>
          ) : null}
          {currentView.annotation_diff.removed_notes.length > 0 ? (
            <p className="mt-1 break-words">
              <span className="font-medium text-primary">{labels.diffRemoved}: </span>
              {currentView.annotation_diff.removed_notes.join(" · ")}
            </p>
          ) : null}
          {currentView.annotation_diff.persisting_notes.length > 0 ? (
            <p className="mt-1 break-words">
              <span className="font-medium text-primary">{labels.diffPersisting}: </span>
              {currentView.annotation_diff.persisting_notes.join(" · ")}
            </p>
          ) : null}
        </div>
      </section>

      <section
        data-testid="proof-status-panel"
        className="flex flex-col gap-2 rounded-md border border-subtle bg-panel p-2 text-xs text-secondary"
      >
        <div className="flex flex-wrap gap-2">
          <span>
            {labels.verify}: {verify.text}
            {currentView.verify?.exit_code !== undefined && currentView.verify?.exit_code !== null
              ? ` (exit ${currentView.verify.exit_code})`
              : ""}
          </span>
          <span>
            {labels.review}: {review.text}
          </span>
          <span>
            {labels.needsAttention}:{" "}
            {currentView.needs_attention && currentView.needs_attention.length > 0
              ? currentView.needs_attention.join(", ")
              : labels.needsAttentionNone}
          </span>
        </div>
        {!currentView.chain_valid ? (
          <p className="text-warning">{labels.chainInvalid}</p>
        ) : null}
        <p>{labels.explicitReview}</p>
        <p>{labels.noAutomerge}</p>
        {currentView.latest_confirmation ? (
          <div className="rounded-sm border border-success-border bg-success-bg px-2 py-1 text-success">
            <p className="font-medium">{labels.confirmed}</p>
            {currentView.latest_confirmation.note ? (
              <p className="mt-0.5 whitespace-pre-wrap break-words">
                {currentView.latest_confirmation.note}
              </p>
            ) : null}
          </div>
        ) : null}
        <div className="flex flex-col gap-1.5 border-t border-subtle pt-2">
          <p>{labels.confirmAcknowledgementOnly}</p>
          <label className="flex flex-col gap-1">
            <span className="text-xs text-muted">{labels.confirmNoteLabel}</span>
            <input
              type="text"
              value={confirmNote}
              maxLength={1000}
              disabled={Boolean(confirmDisabledReason) || confirming}
              onChange={(event) => setConfirmNote(event.target.value)}
              aria-label={labels.confirmNoteLabel}
              className="h-7 w-full max-w-md rounded-sm border border-default bg-input px-2 text-sm text-primary placeholder:text-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring disabled:opacity-50"
            />
          </label>
          <div className="flex flex-wrap items-center gap-2">
            <Button
              data-testid="confirm-proof-button"
              variant="primary"
              size="sm"
              disabled={Boolean(confirmDisabledReason) || confirming}
              title={confirmDisabledReason ?? labels.confirmAcknowledgementOnly}
              onClick={() => void onConfirmClick()}
            >
              <Check className="size-3.5" aria-hidden="true" />
              {latestProofConfirmed
                ? labels.acknowledgedButton
                : confirming
                  ? labels.confirming
                  : labels.confirmButton}
            </Button>
            {confirmDisabledReason && !latestProofConfirmed ? (
              <span className="text-muted">{confirmDisabledReason}</span>
            ) : null}
            {confirmError ? (
              <span role="alert" className="text-danger">
                {confirmError}
              </span>
            ) : null}
          </div>
        </div>
      </section>

      {onOpenTask ? (
        <footer className="flex justify-end">
          <Button
            variant="link"
            size="sm"
            onClick={() => onOpenTask(currentView.task_id, currentView.project_id)}
          >
            {labels.openTask}
          </Button>
        </footer>
      ) : null}
    </div>
  );
}

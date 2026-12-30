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

function isVisualArtifact(kind: VisualProofArtifactKind): boolean {
  return (
    kind === "screenshot" ||
    kind === "annotated_png" ||
    kind === "contact_sheet" ||
    kind === "video"
  );
}

type ResolvedArtifact = VisualProofArtifactView & { src: string | null };

function resolveArtifacts(
  artifacts: VisualProofArtifactView[],
  artifactUrl: (id: string) => string,
  readOnly: boolean,
): ResolvedArtifact[] {
  return artifacts.map((artifact) => {
    const image = isVisualArtifact(artifact.kind) && artifact.kind !== "video";
    const video = artifact.kind === "video" &&
      (artifact.mime === "video/webm" || artifact.mime === "video/mp4") &&
      Number.isSafeInteger(artifact.size_bytes) &&
      artifact.size_bytes > 0 && artifact.size_bytes <= 8 * 1024 * 1024;
    const url = artifact.available && (!readOnly || image || video)
      ? artifactUrl(artifact.artifact_id)?.trim()
      : "";
    const localPreview = (image || video) && /^blob:\S+$/i.test(url);
    const download = !readOnly && /^(?:https?:\/\/|\/(?!\/)|\.{1,2}\/)/i.test(url);
    return { ...artifact, src: localPreview || download ? url : null };
  });
}

function primaryArtifact(artifacts: ResolvedArtifact[]) {
  const visuals = artifacts.filter((artifact) => isVisualArtifact(artifact.kind));
  return visuals.find((artifact) => artifact.src) ?? visuals[0];
}

// V1 proof timecodes have no artifact ID. Availability cannot disambiguate
// the original upload: even expired files count toward the visual ref total.
function matchesProofTimeline(round: VisualProofRoundView, file?: ResolvedArtifact) {
  const refs = round.artifacts?.filter(ref => isVisualArtifact(ref.kind));
  const target = refs?.[0];
  return refs?.length === 1 && target?.kind === "video" && file?.kind === "video" &&
    target.artifact_id === file.artifact_id && target.sha256 === file.sha256;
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

function seekSeconds(time: VisualProofAnnotation["time"], duration: number) {
  if (!time || !Number.isFinite(duration) || duration <= 0) return null;
  const { at_ms: at, start_ms: start, end_ms: end } = time;
  if (at !== undefined) {
    return start === undefined && end === undefined && Number.isSafeInteger(at) &&
      at >= 0 && at / 1000 <= duration ? at / 1000 : null;
  }
  return start !== undefined && end !== undefined && Number.isSafeInteger(start) &&
    Number.isSafeInteger(end) && start >= 0 && start < end && end / 1000 <= duration
    ? start / 1000 : null;
}

function AnnotationList({
  player,
  title,
  annotations,
  labels,
  emptyText,
}: {
  player: { video: HTMLVideoElement; duration: number } | null;
  title: string;
  annotations: VisualProofAnnotation[];
  labels: Record<VisualProofLabelKey, string>;
  emptyText: string;
}) {
  const video = player?.video;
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
            const seconds = seekSeconds(annotation.time, player?.duration ?? NaN);
            const label = formatVisualProofLabel(labels.annotationLabel, { index: index + 1 });
            const note = annotation.note?.trim() ? annotation.note : labels.noNote;
            return (
              <li
                key={annotation.id}
                data-annotation-list-id={annotation.id}
                className="rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-xs text-primary"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-medium">
                    {label} · {labels[annotation.type]}
                    {annotation.type === "pin" && annotation.number !== undefined
                      ? ` #${annotation.number}`
                      : ""}
                  </span>
                  {time && video && seconds !== null ? (
                    <Button
                      type="button"
                      size="xs"
                      variant="secondary"
                      aria-label={`${title}: ${formatVisualProofLabel(labels.seekVideo, { time })}`}
                      onClick={() => {
                        if (!video.isConnected || seekSeconds(annotation.time, video.duration) !== seconds) return;
                        if (!video.paused) video.pause();
                        video.currentTime = seconds;
                      }}
                    >
                      {time}
                    </Button>
                  ) : time ? <span className="font-mono text-muted">{time}</span> : null}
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
  mediaLoading,
  labels,
}: {
  artifacts: ResolvedArtifact[];
  mediaLoading: boolean;
  labels: Record<VisualProofLabelKey, string>;
}) {
  const entries = artifacts.filter((artifact) => !artifact.src?.toLowerCase().startsWith("blob:"));
  if (entries.length === 0) return null;
  return (
    <ul className="flex flex-wrap gap-x-3 gap-y-1 text-xs" aria-label={labels.artifactsLabel}>
      {entries.map((artifact) => {
        const label = formatVisualProofLabel(labels.artifactLabel, {
          kind: labels[artifact.kind],
        });
        const filename = artifact.filename || label;
        if (!artifact.src) {
          return (
            <li key={`${artifact.kind}-${artifact.artifact_id}`} className="text-muted">
              {filename}: {mediaLoading ? labels.mediaLoading : labels.artifactUnavailable}
            </li>
          );
        }
        return (
          <li key={`${artifact.kind}-${artifact.artifact_id}`}>
            <a
              href={artifact.src}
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

function ImageStage({
  side, primary, annotations, showAnnotations, stageLabel,
}: {
  side: "original" | "proof";
  primary: ResolvedArtifact;
  annotations: VisualProofAnnotation[];
  showAnnotations: boolean;
  stageLabel: string;
}) {
  return (
    <div className="relative w-full overflow-hidden">
      <img
        data-testid={`${side}-image`}
        className="block h-auto w-full bg-canvas object-contain"
        src={primary.src ?? undefined}
        alt={primary.filename || stageLabel}
        width={primary.width ?? undefined}
        height={primary.height ?? undefined}
        loading="lazy"
      />
      <AnnotationOverlay
        annotations={annotations.filter(annotation => !annotation.time)}
        show={showAnnotations}
        label={stageLabel}
        testId={`${side}-overlay`}
      />
    </div>
  );
}

// Match packages/annotations/timecode: a decoded frame may land just off a marker.
const MARKER_TOLERANCE_MS = 150;

function videoKey(round: VisualProofRoundView | null | undefined, file?: ResolvedArtifact) {
  return file?.kind === "video" && file.src
    ? JSON.stringify([round?.id, file.artifact_id, file.sha256, file.mime, file.src])
    : null;
}

function usePaneVideo() {
  const [player, setPlayer] = React.useState<{ key: string; video: HTMLVideoElement } | null>(null);
  const attach = React.useCallback((key: string, video: HTMLVideoElement | null) => {
    setPlayer(video ? { key, video } : null);
  }, []);
  const video = player?.video;
  const subscribe = React.useCallback((notify: () => void) => {
    const events = ["loadedmetadata", "durationchange", "emptied"];
    for (const event of events) video?.addEventListener(event, notify);
    return () => {
      for (const event of events) video?.removeEventListener(event, notify);
    };
  }, [video]);
  const duration = React.useSyncExternalStore(subscribe, () => video?.duration ?? NaN, () => NaN);
  return { attach, forKey: (key: string | null) => player?.key === key ? { video: player.video, duration } : null };
}

function VideoStage({
  side, primary, annotations, showAnnotations, stageLabel, labels, videoRef, sourceKey,
}: {
  side: "original" | "proof";
  primary: ResolvedArtifact;
  annotations: VisualProofAnnotation[];
  showAnnotations: boolean;
  stageLabel: string;
  labels: Record<VisualProofLabelKey, string>;
  videoRef: ReturnType<typeof usePaneVideo>["attach"];
  sourceKey: string;
}) {
  const [failed, setFailed] = React.useState(false);
  const [ms, setMs] = React.useState(0);
  const [playing, setPlaying] = React.useState<HTMLVideoElement | null>(null);
  const sync = (event: React.SyntheticEvent<HTMLVideoElement>) =>
    setMs(Math.round(event.currentTarget.currentTime * 1000));
  const attach = React.useCallback((video: HTMLVideoElement | null) => {
    if (!video) return;
    videoRef(sourceKey, video);
    // Revoking a blob URL prevents new reads, but a detached player can
    // still have decoded media. Stop it when this particular pane goes away.
    return () => {
      if (!video.paused) video.pause();
      videoRef(sourceKey, null);
    };
  }, [videoRef, sourceKey]);

  // Native timeupdate events alone can skip short annotations during playback.
  React.useEffect(() => {
    if (!playing || failed || !showAnnotations || !annotations.some(a => a.time)) return;
    let frame: number;
    const tick = () => {
      setMs(Math.round(playing.currentTime * 1000));
      frame = requestAnimationFrame(tick);
    };
    tick();
    return () => cancelAnimationFrame(frame);
  }, [playing, failed, annotations, showAnnotations]);

  if (failed) {
    return <p role="status" className="p-4 text-xs text-warning">{labels.videoError}</p>;
  }
  const visible = annotations.filter(({ time }) => {
    if (!time) return true;
    if (time.at_ms !== undefined) return Math.abs(time.at_ms - ms) <= MARKER_TOLERANCE_MS;
    return time.start_ms !== undefined && time.end_ms !== undefined &&
      time.start_ms <= ms && ms <= time.end_ms;
  });
  return (
    <>
      <video
        ref={attach}
        data-testid={`${side}-video`}
        className="block h-auto w-full bg-canvas object-contain"
        style={{ aspectRatio: primary.width && primary.height
          ? `auto ${primary.width} / ${primary.height}` : "auto 16 / 9" }}
        controls
        preload="metadata"
        aria-label={formatVisualProofLabel(labels.artifactLabel, { kind: labels.video })}
        onLoadedMetadata={sync}
        onTimeUpdate={sync}
        onSeeked={sync}
        onPlaying={event => setPlaying(event.currentTarget)}
        onPause={event => { setPlaying(null); sync(event); }}
        onError={() => setFailed(true)}
      >
        <source src={primary.src ?? undefined} type={primary.mime} onError={() => setFailed(true)} />
      </video>
      <AnnotationOverlay
        annotations={visible}
        show={showAnnotations}
        label={stageLabel}
        testId={`${side}-overlay`}
      />
    </>
  );
}

function MediaPane({
  videoRef,
  side,
  title,
  summary,
  annotations,
  artifacts,
  showAnnotations,
  readOnly,
  mediaLoading,
  labels,
  selectedRound,
}: {
  side: "original" | "proof";
  title: string;
  summary?: string | null;
  annotations: VisualProofAnnotation[];
  artifacts: ResolvedArtifact[];
  showAnnotations: boolean;
  readOnly: boolean;
  mediaLoading: boolean;
  labels: Record<VisualProofLabelKey, string>;
  selectedRound?: VisualProofRoundView | null;
  videoRef: ReturnType<typeof usePaneVideo>["attach"];
}) {
  const primary = primaryArtifact(artifacts);
  const sourceKey = videoKey(selectedRound, primary);
  const stageLabel = side === "original"
    ? labels.originalStage
    : title === labels.selectedRound ? title : labels.proofStage;
  const testId = `${side}-pane`;
  return (
    <section
      data-testid={testId}
      data-slot="visual-proof-pane"
      className="flex min-w-0 flex-col gap-2 rounded-md border border-subtle bg-panel p-2"
      aria-label={title}
    >
      <header className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-sm font-semibold text-primary">{title}</h3>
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
        className={cn("relative mx-auto flex w-full items-center justify-center overflow-hidden rounded-sm border border-subtle bg-canvas",
          !primary?.src && "min-h-24")}
      >
        {!selectedRound && side === "proof" ? (
          <p className="p-4 text-center text-xs text-muted">{labels.noProofRound}</p>
        ) : !primary ? (
          <p className="flex items-center gap-1.5 p-4 text-center text-xs text-muted">
            <ImageIcon className="size-3.5" aria-hidden="true" />
            {labels.noArtifacts}
          </p>
        ) : !primary.src && mediaLoading ? (
          <p role="status" className="p-4 text-center text-xs text-secondary">{labels.mediaLoading}</p>
        ) : !primary.src ? (
          <p
            role="status"
            className="flex items-center gap-1.5 p-4 text-center text-xs text-warning"
          >
            <AlertTriangle className="size-3.5" aria-hidden="true" />
            {labels.artifactUnavailable}
          </p>
        ) : sourceKey ? (
          <VideoStage
            key={sourceKey}
            sourceKey={sourceKey}
            side={side}
            primary={primary}
            videoRef={videoRef}
            annotations={annotations}
            showAnnotations={showAnnotations}
            stageLabel={stageLabel}
            labels={labels}
          />
        ) : (
          <ImageStage
            side={side}
            primary={primary}
            annotations={annotations}
            showAnnotations={showAnnotations}
            stageLabel={stageLabel}
          />
        )}
      </div>
      {!readOnly && <ArtifactLinks artifacts={artifacts} mediaLoading={mediaLoading} labels={labels} />}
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
  /** Controlled history selection. Omit for internal selection, initially the latest proof. */
  selectedRoundId?: string;
  /** Called on user selection only; a controlled parent must supply the new ID. */
  onRoundChange?: (id: string) => void;
  /** Hide acknowledgement controls and downloads; preview verified local blob images and small videos. */
  readOnly?: boolean;
  /** Show a pending status for unavailable media while the host verifies files. */
  mediaLoading?: boolean;
  /** Preloaded compare view from `GET /api/v1/tasks/{task_id}/visual-proof`. */
  view?: VisualProofCompareView | null;
  /** Task id used to fetch the compare view when `view` is not supplied. */
  taskId?: string;
  /** Expected project id, also passed to the loader. */
  projectId?: string;
  /** Optional exact task revision expected in the comparison. */
  revision?: number;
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
export function VisualProofCompare(props: VisualProofCompareProps) {
  const { taskId, implementationTaskId, projectId, revision, view, readOnly = false,
    loadCompare, fetcher, apiBasePath = "/api/v1", onRetry } = props;
  const effectiveTaskId = taskId ?? implementationTaskId;
  const [reloadToken, setReloadToken] = React.useState(0);
  // Each transition (including A → B → A) gets its own request identity.
  // Never wait for passive effect cleanup to hide a previous result.
  const request = React.useMemo(() => {
    if (view !== undefined || !effectiveTaskId || (readOnly && !loadCompare)) return null;
    return { effectiveTaskId, projectId, revision, loadCompare, fetcher, apiBasePath, reloadToken };
  }, [view, effectiveTaskId, projectId, revision, readOnly, loadCompare, fetcher, apiBasePath, reloadToken]);
  const [response, setResponse] = React.useState<{
    request: NonNullable<typeof request>;
    result: VisualProofCompareView | null;
  }>();

  React.useEffect(() => {
    if (!request) return;
    let cancelled = false;
    const run = async () => {
      const { effectiveTaskId, projectId, loadCompare, fetcher, apiBasePath } = request;
      if (loadCompare) return loadCompare(effectiveTaskId, projectId);
      const response = await (fetcher ?? fetch)(
        `${apiBasePath}/tasks/${encodeURIComponent(effectiveTaskId)}/visual-proof`,
        { method: "GET", credentials: "include", headers: { Accept: "application/json" } },
      );
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      return await response.json() as VisualProofCompareView;
    };
    void run().then(
      result => { if (!cancelled) setResponse({ request, result }); },
      () => { if (!cancelled) setResponse({ request, result: null }); },
    );
    return () => { cancelled = true; };
  }, [request]);

  const active = response?.request === request ? response : undefined;
  const candidate = view !== undefined ? view : active?.result;
  const matches = candidate && candidate.task && candidate.task.id === candidate.task_id &&
    candidate.task.project_id === candidate.project_id && candidate.task.revision === candidate.revision &&
    (effectiveTaskId === undefined || candidate.task_id === effectiveTaskId) &&
    (projectId === undefined || candidate.project_id === projectId) &&
    (revision === undefined || candidate.revision === revision);
  const currentView = matches ? candidate : null;
  const failed = (active || candidate) && !currentView;
  const errorTitle = props.labels?.errorTitle ?? visualProofLabels(props.locale ?? "en").errorTitle;
  return (
    <CompareContent
      {...props}
      key={currentView && JSON.stringify([currentView.project_id, currentView.task_id, currentView.revision, readOnly])}
      view={currentView}
      loading={props.loading ?? Boolean(request && !active)}
      error={props.error ?? (failed ? errorTitle : null)}
      onRetry={onRetry ?? (() => setReloadToken(token => token + 1))}
    />
  );
}

function CompareContent({
  selectedRoundId,
  onRoundChange,
  readOnly = false,
  mediaLoading = false,
  view: currentView,
  locale = "en",
  labels: labelOverrides,
  loading: isLoading,
  error: shownError,
  onRetry: retryHandler,
  apiBasePath = "/api/v1",
  artifactUrl,
  onConfirm,
  onOpenTask,
  className,
}: VisualProofCompareProps) {
  const baseLabels = visualProofLabels(locale);
  const labels = React.useMemo(
    () => ({ ...baseLabels, ...(labelOverrides ?? {}) }) as Record<VisualProofLabelKey, string>,
    [baseLabels, labelOverrides],
  );
  const resolveArtifactUrl = React.useMemo(
    () => artifactUrl ?? ((artifactId: string) => readOnly ? "" : `${apiBasePath}/artifacts/${encodeURIComponent(artifactId)}`),
    [artifactUrl, apiBasePath, readOnly],
  );
  const [showAnnotations, setShowAnnotations] = React.useState(true);
  const [compareMode, setCompareMode] = React.useState<"side" | "slider">("side");
  const [sliderPosition, setSliderPosition] = React.useState(50);
  const [confirmNote, setConfirmNote] = React.useState("");
  const [confirming, setConfirming] = React.useState(false);
  const [confirmError, setConfirmError] = React.useState<string | null>(null);
  const [acknowledgedRoundId, setAcknowledgedRoundId] = React.useState<string | null>(null);
  const [internalRoundId, setInternalRoundId] = React.useState<string>();
  const originalVideo = usePaneVideo();
  const proofVideo = usePaneVideo();

  const history = currentView?.rounds ?? [];
  const latest = currentView?.latest_proof_round?.kind === "proof"
    ? currentView.latest_proof_round
    : history.find((round) => round.kind === "proof" && round.is_latest_proof);
  const latestProofId = latest?.id ?? null;
  const rounds = latest && !history.some((round) => round.id === latest.id)
    ? [...history, latest]
    : history;
  const requestedId = selectedRoundId ?? internalRoundId;
  const selectedRound = latest
    ? rounds.find((round) => round.id === requestedId) ?? latest
    : null;
  const selectedIsLatestProof = selectedRound !== null && selectedRound.id === latestProofId;

  const originalDetails = React.useMemo(() => {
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
          available: !readOnly,
        },
      ];
    }
    return [];
  }, [currentView, readOnly]);

  const proofDetails = selectedRound?.artifact_details?.length
    ? selectedRound.artifact_details
    : selectedIsLatestProof ? currentView?.proof_artifacts ?? [] : [];

  const originalAnnotations = React.useMemo(
    () =>
      currentView?.original_annotations ??
      currentView?.original_round?.annotations ??
      currentView?.original_capture?.annotations ??
      [],
    [currentView],
  );
  const selectedRoundAnnotations = selectedRound?.annotations ??
    (selectedIsLatestProof ? currentView?.proof_annotations ?? [] : []);
  const latestProofConfirmed = Boolean(
    currentView?.latest_proof_confirmed ||
      (latestProofId !== null && acknowledgedRoundId === latestProofId),
  );
  const confirmDisabledReason = !latestProofId
    ? labels.noProofRound
    : !selectedIsLatestProof || !currentView?.latest_proof_is_latest_round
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
  const originalArtifacts = resolveArtifacts(originalDetails, resolveArtifactUrl, readOnly);
  const proofArtifacts = resolveArtifacts(proofDetails, resolveArtifactUrl, readOnly);
  const originalImage = primaryArtifact(originalArtifacts);
  const proofImage = primaryArtifact(proofArtifacts);
  const proofPlayer = selectedRound?.kind === "proof" && !matchesProofTimeline(selectedRound, proofImage)
    ? null : proofVideo.forKey(videoKey(selectedRound, proofImage));
  const proofOverlay = selectedRound?.kind === "proof"
    ? selectedRoundAnnotations.filter(({ time }) => !time || seekSeconds(time, proofPlayer?.duration ?? NaN) !== null)
    : selectedRoundAnnotations;
  const canSlide = Boolean(
    originalImage?.src && originalImage.kind !== "video" &&
    proofImage?.src && proofImage.kind !== "video",
  );
  const showSlider = compareMode === "slider" && canSlide;
  const proofPaneTitle = selectedRound && !selectedIsLatestProof
    ? labels.selectedRound
    : labels.proof;

  return (
    <div
      data-slot="visual-proof-compare"
      data-locale={locale}
      className={cn(
        "@container flex min-w-0 flex-col gap-3 rounded-md border border-subtle bg-window p-3 text-primary wrap-anywhere",
        className,
      )}
    >
      <header className="flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0">
          <h2 className="text-base font-semibold text-primary">{labels.title}</h2>
          <p className="text-xs text-secondary">{currentView.task.title}</p>
        </div>
        <div className="flex min-w-0 flex-wrap items-center gap-1.5 [&>span]:max-w-full [&>span]:whitespace-normal [&>span]:leading-snug">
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
        {selectedRound && (
          <label className="flex min-w-0 flex-wrap items-center gap-1.5 text-xs text-primary">
            <span>{labels.roundHistory}</span>
            <select
              data-testid="proof-round-select"
              aria-label={labels.roundHistory}
              value={selectedRound.id}
              disabled={rounds.length < 2 || (selectedRoundId !== undefined && !onRoundChange)}
              onChange={(event) => {
                const id = event.target.value;
                if (selectedRoundId === undefined) setInternalRoundId(id);
                onRoundChange?.(id);
              }}
              className="h-6 min-w-0 max-w-full rounded-sm border border-default bg-input px-1.5 text-xs text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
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
        )}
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
        <div role="group" aria-label={labels.modeLabel} className="flex flex-wrap items-center gap-1">
          <Button
            variant={!showSlider ? "primary" : "secondary"}
            size="xs"
            aria-pressed={!showSlider}
            onClick={() => setCompareMode("side")}
          >
            {labels.modeSideBySide}
          </Button>
          <Button
            variant={showSlider ? "primary" : "secondary"}
            size="xs"
            disabled={!canSlide}
            aria-pressed={showSlider}
            onClick={() => setCompareMode("slider")}
          >
            {labels.modeSlider}
          </Button>
        </div>
        {currentView.needs_attention && currentView.needs_attention.length > 0 ? (
          <div className="flex flex-wrap items-center gap-1">
            <span className="text-xs text-muted">{labels.needsAttention}:</span>
            {currentView.needs_attention.map((reason) => (
              <Badge key={reason} variant="warning" className="max-w-full whitespace-normal">
                {reason}
              </Badge>
            ))}
          </div>
        ) : null}
      </div>

      {showSlider && originalImage && proofImage ? (
        <div className="flex flex-col gap-2" data-testid="proof-slider">
          <div className="flex flex-wrap justify-between gap-2 text-xs text-secondary">
            <span>{labels.original}</span>
            <span>{proofPaneTitle}</span>
          </div>
          <div className="grid w-full grid-cols-1 overflow-hidden rounded-sm border border-subtle bg-canvas">
            <div
              className="col-start-1 row-start-1 min-w-0"
              data-testid="slider-original-layer"
            >
              <ImageStage
                side="original"
                primary={originalImage}
                stageLabel={labels.originalStage}
                annotations={originalAnnotations}
                showAnnotations={showAnnotations}
              />
            </div>
            <div
              className="col-start-1 row-start-1 min-w-0 bg-canvas"
              data-testid="slider-proof-layer"
              style={{ clipPath: `inset(0 0 0 ${sliderPosition}%)` }}
            >
              <ImageStage
                side="proof"
                primary={proofImage}
                stageLabel={proofPaneTitle}
                annotations={selectedRoundAnnotations}
                showAnnotations={showAnnotations}
              />
            </div>
          </div>
          <label className="flex flex-wrap items-center gap-2 text-xs text-secondary">
            <span>{labels.sliderLabel}</span>
            <input
              type="range"
              min={0}
              max={100}
              value={sliderPosition}
              aria-label={labels.sliderLabel}
              aria-valuetext={`${sliderPosition}% ${labels.original}, ${100 - sliderPosition}% ${proofPaneTitle}`}
              onChange={(event) => setSliderPosition(Number(event.target.value))}
              className="min-w-16 flex-1 accent-brand focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
            />
            <span className="w-9 text-right font-mono">{sliderPosition}%</span>
          </label>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-3 @2xl:grid-cols-2">
          <MediaPane
            side="original"
            videoRef={originalVideo.attach}
            title={labels.original}
            summary={originalSummary}
            annotations={originalAnnotations}
            artifacts={originalArtifacts}
            showAnnotations={showAnnotations}
            readOnly={readOnly}
            mediaLoading={mediaLoading}
            labels={labels}
            selectedRound={currentView.original_round ?? null}
          />
          <MediaPane
            side="proof"
            videoRef={proofVideo.attach}
            title={proofPaneTitle}
            summary={proofSummary}
            annotations={proofOverlay}
            artifacts={proofArtifacts}
            showAnnotations={showAnnotations}
            readOnly={readOnly}
            mediaLoading={mediaLoading}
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
        <div className="grid grid-cols-1 gap-3 @2xl:grid-cols-2">
          <AnnotationList
            player={originalVideo.forKey(videoKey(currentView.original_round, originalImage))}
            title={labels.originalNotes}
            annotations={originalAnnotations}
            labels={labels}
            emptyText={labels.noNotes}
          />
          <AnnotationList
            player={proofPlayer}
            title={selectedRound && !selectedIsLatestProof ? labels.selectedNotes : labels.proofNotes}
            annotations={selectedRoundAnnotations}
            labels={labels}
            emptyText={labels.noNotes}
          />
        </div>
        {selectedIsLatestProof && (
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
        )}
      </section>

      <section
        data-testid="proof-status-panel"
        className="flex flex-col gap-2 rounded-md border border-subtle bg-panel p-2 text-xs text-secondary"
      >
        <div className="flex flex-wrap gap-2">
          <span>
            {labels.verify}: {verify.text}
            {currentView.verify?.exit_code !== undefined && currentView.verify?.exit_code !== null
              ? ` (${labels.exitCode} ${currentView.verify.exit_code})`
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
        <p className="border-t border-subtle pt-2">{labels.confirmAcknowledgementOnly}</p>
        {!readOnly && (
          <div className="flex flex-col gap-1.5">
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
        )}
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

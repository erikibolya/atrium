import * as React from "react";
import {
  AppWindow,
  Camera,
  CircleAlert,
  Loader2,
  Monitor,
  RefreshCw,
  Video,
} from "lucide-react";
import type { Point } from "@atrium/annotations";
import { Badge, Button, cn } from "@atrium/ui";
import { captureErrorLabel } from "./errors";
import { useCaptureI18n } from "./i18n";
import {
  dragNormalizedRect,
  pointerToNormalized,
} from "./annotation-state";
import { isValidRegion, regionToPercent } from "./draft";
import type {
  CaptureCapabilities,
  CaptureDisplaySource,
  CaptureMode,
  NormalizedRegion,
} from "./types";

export interface CaptureSetupProps {
  capabilities: CaptureCapabilities | null;
  capabilitiesLoading: boolean;
  capabilitiesError: unknown;
  sources: CaptureDisplaySource[];
  sourcesLoading: boolean;
  sourcesError: unknown;
  mode: CaptureMode;
  onModeChange: (mode: CaptureMode) => void;
  selectedSourceId: string | null;
  onSelectSource: (id: string) => void;
  onRetrySources: () => void;
  captureBusy: boolean;
  captureError: unknown;
  onCapture: () => void;
  region: NormalizedRegion | null;
  onRegionChange: (region: NormalizedRegion | null) => void;
  regionError: boolean;
  onRegionInvalid: () => void;
  videoConsent: boolean;
  onVideoConsentChange: (value: boolean) => void;
  recording: { startedAt: number; elapsedMs: number } | null;
  videoBusy: boolean;
  videoError: unknown;
  onStartVideo: () => void;
  onStopVideo: () => void;
  onCancelVideo: () => void;
}

const MODE_KEYS = {
  screen: "capture.mode.screen",
  window: "capture.mode.window",
  region: "capture.mode.region",
} as const;

const CAPTURE_KEYS = {
  screen: "capture.capture.screen",
  window: "capture.capture.window",
  region: "capture.capture.region",
} as const;

export function CaptureSetup({
  capabilities,
  capabilitiesLoading,
  capabilitiesError,
  sources,
  sourcesLoading,
  sourcesError,
  mode,
  onModeChange,
  selectedSourceId,
  onSelectSource,
  onRetrySources,
  captureBusy,
  captureError,
  onCapture,
  region,
  onRegionChange,
  regionError,
  onRegionInvalid,
  videoConsent,
  onVideoConsentChange,
  recording,
  videoBusy,
  videoError,
  onStartVideo,
  onStopVideo,
  onCancelVideo,
}: CaptureSetupProps) {
  const { t, formatBytes, formatDuration } = useCaptureI18n();
  const pickerRef = React.useRef<HTMLDivElement | null>(null);
  const [drag, setDrag] = React.useState<{ start: Point; end: Point } | null>(null);
  const dragRef = React.useRef<{ start: Point; end: Point } | null>(null);
  dragRef.current = drag;

  const wantedKind: "screen" | "window" = mode === "window" ? "window" : "screen";
  const modeSources = sources.filter((source) => source.kind === wantedKind);
  const selectedSource = modeSources.find((source) => source.id === selectedSourceId) ?? null;
  const screenshotsAvailable = capabilities
    ? capabilities.screenshots && (mode !== "region" || capabilities.regions) && (mode !== "window" || capabilities.windows)
    : false;
  const unavailable = Boolean(capabilities && !capabilities.screenshots);
  const isUnavailable = unavailable || (mode === "region" && capabilities !== null && !capabilities.regions);

  const pickerPoint = (clientX: number, clientY: number): Point => {
    const rect = pickerRef.current?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    return pointerToNormalized(
      { left: rect.left, top: rect.top, width: rect.width, height: rect.height },
      clientX,
      clientY,
    );
  };

  const handlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    const start = pickerPoint(event.clientX, event.clientY);
    setDrag({ start, end: start });
    try {
      event.currentTarget.setPointerCapture(event.pointerId);
    } catch {
      // jsdom pointer capture may be unavailable.
    }
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    const active = dragRef.current;
    if (!active) return;
    setDrag({ ...active, end: pickerPoint(event.clientX, event.clientY) });
  };

  const handlePointerUp = (event: React.PointerEvent<HTMLDivElement>) => {
    const active = dragRef.current;
    setDrag(null);
    if (!active) return;
    const end = pickerPoint(event.clientX, event.clientY);
    const rect = dragNormalizedRect(active.start, end);
    if (isValidRegion(rect) && rect.width > 0.001 && rect.height > 0.001) {
      onRegionChange(rect);
    } else {
      onRegionInvalid();
    }
  };

  const previewRegion = drag ? dragNormalizedRect(drag.start, drag.end) : region;
  const selectedPercent = region ? regionToPercent(region) : null;

  return (
    <section
      aria-label={t("capture.setup.title")}
      data-testid="capture-setup"
      className="flex min-h-0 flex-1 flex-col overflow-auto bg-canvas p-4"
    >
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-3">
        <div>
          <h1 className="text-base font-semibold text-primary">{t("capture.setup.title")}</h1>
          <p className="mt-0.5 text-xs text-secondary">{t("capture.setup.subtitle")}</p>
        </div>

        <div className="rounded-md border border-subtle bg-panel p-3 shadow-[var(--atrium-shadow-panel)]">
          <div className="flex flex-wrap items-center gap-2">
            <span id="capture-mode-label" className="text-[11px] font-semibold uppercase tracking-wide text-muted">
              {t("capture.mode.label")}
            </span>
            <div role="group" aria-labelledby="capture-mode-label" className="inline-flex rounded-sm border border-subtle bg-toolbar p-0.5">
              {(["screen", "window", "region"] as const).map((item) => {
                const active = mode === item;
                return (
                  <button
                    key={item}
                    type="button"
                    aria-pressed={active}
                    data-mode={item}
                    onClick={() => onModeChange(item)}
                    className={cn(
                      "inline-flex h-6 items-center gap-1.5 rounded-sm px-2 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                      active
                        ? "bg-panel text-primary shadow-[var(--atrium-shadow-panel)]"
                        : "text-secondary hover:bg-hover hover:text-primary",
                    )}
                  >
                    {item === "screen" ? (
                      <Monitor className="size-3.5" aria-hidden="true" />
                    ) : item === "window" ? (
                      <AppWindow className="size-3.5" aria-hidden="true" />
                    ) : (
                      <Camera className="size-3.5" aria-hidden="true" />
                    )}
                    {t(MODE_KEYS[item])}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="mt-3">
            <h2 className="mb-1.5 text-[11px] font-semibold uppercase tracking-wide text-muted">
              {t("capture.sources.aria")}
            </h2>
            {capabilitiesLoading ? (
              <p role="status" className="flex items-center gap-2 text-xs text-secondary">
                <Loader2 className="size-3.5 animate-spin text-brand" aria-hidden="true" />
                {t("capture.sources.loading")}
              </p>
            ) : capabilitiesError ? (
              <div role="alert" className="flex flex-wrap items-center gap-2 rounded-sm border border-danger-border bg-danger-bg px-2 py-1.5 text-xs text-danger">
                <CircleAlert className="size-3.5 shrink-0" aria-hidden="true" />
                <span>{captureErrorLabel(t, capabilitiesError)}</span>
                <Button variant="secondary" size="xs" onClick={onRetrySources}>
                  <RefreshCw className="size-3" aria-hidden="true" />
                  {t("capture.sources.retry")}
                </Button>
              </div>
            ) : isUnavailable ? (
              <div
                role="status"
                data-testid="capture-unavailable"
                className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1.5 text-xs text-warning"
              >
                <p className="font-medium">{t("capture.sources.unavailable")}</p>
                <p className="mt-0.5 text-secondary">{t("capture.sources.unavailableBody")}</p>
              </div>
            ) : sourcesLoading ? (
              <p role="status" className="flex items-center gap-2 text-xs text-secondary">
                <Loader2 className="size-3.5 animate-spin text-brand" aria-hidden="true" />
                {t("capture.sources.loading")}
              </p>
            ) : sourcesError ? (
              <div role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1.5 text-xs text-danger">
                <p>{t("capture.sources.error")}</p>
                <Button variant="secondary" size="xs" className="mt-1" onClick={onRetrySources}>
                  <RefreshCw className="size-3" aria-hidden="true" />
                  {t("capture.sources.retry")}
                </Button>
              </div>
            ) : modeSources.length === 0 ? (
              <p className="text-xs text-muted" data-testid="capture-sources-empty">
                {t("capture.sources.empty")}
              </p>
            ) : (
              <ul role="list" aria-label={t("capture.sources.aria")} className="grid gap-1 sm:grid-cols-2">
                {modeSources.map((source) => {
                  const active = source.id === selectedSourceId;
                  return (
                    <li key={source.id}>
                      <button
                        type="button"
                        aria-pressed={active}
                        data-source-id={source.id}
                        onClick={() => onSelectSource(source.id)}
                        className={cn(
                          "flex w-full items-center gap-2 rounded-sm border px-2 py-1.5 text-left text-xs transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                          active
                            ? "border-brand bg-selected text-primary"
                            : "border-default bg-panel-raised text-secondary hover:bg-hover hover:text-primary",
                        )}
                      >
                        {source.kind === "screen" ? (
                          <Monitor className="size-3.5 shrink-0 text-brand" aria-hidden="true" />
                        ) : (
                          <AppWindow className="size-3.5 shrink-0 text-brand" aria-hidden="true" />
                        )}
                        <span className="min-w-0 flex-1">
                          <span className="block truncate font-medium">{source.title}</span>
                          <span className="block truncate font-mono text-[10px] text-muted">
                            {source.bounds.width}×{source.bounds.height} @{source.scale_factor}
                          </span>
                        </span>
                        {source.primary ? (
                          <Badge variant="brand">{t("capture.sources.primary")}</Badge>
                        ) : null}
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>

          {mode === "region" && !isUnavailable && capabilities ? (
            <div className="mt-3 rounded-sm border border-subtle bg-panel-raised p-2">
              <div className="flex items-center justify-between gap-2">
                <h3 className="text-xs font-semibold text-primary">{t("capture.region.title")}</h3>
                {region && selectedPercent ? (
                  <span className="font-mono text-[11px] text-secondary" data-testid="capture-region-summary">
                    {t("capture.region.selected", selectedPercent)}
                  </span>
                ) : null}
              </div>
              <p className="mt-0.5 text-[11px] text-muted">
                {selectedSource?.preview_data_url
                  ? t("capture.region.hint")
                  : t("capture.region.previewMissing")}
              </p>
              <div
                ref={pickerRef}
                role="group"
                aria-label={t("capture.region.aria")}
                data-testid="capture-region-picker"
                tabIndex={0}
                onPointerDown={handlePointerDown}
                onPointerMove={handlePointerMove}
                onPointerUp={handlePointerUp}
                onPointerCancel={() => setDrag(null)}
                className="relative mt-2 aspect-video w-full cursor-crosshair touch-none overflow-hidden rounded-sm border border-default bg-canvas focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
              >
                {selectedSource?.preview_data_url ? (
                  <img
                    data-testid="capture-region-preview"
                    src={selectedSource.preview_data_url}
                    alt={selectedSource.title}
                    draggable={false}
                    className="pointer-events-none absolute inset-0 h-full w-full select-none object-contain"
                  />
                ) : (
                  <div className="pointer-events-none absolute inset-0 flex items-center justify-center p-2 text-center text-[11px] text-muted">
                    {selectedSource ? selectedSource.title : t("capture.sources.empty")}
                  </div>
                )}
                {previewRegion ? (
                  <div
                    data-testid="capture-region-selection"
                    data-region={`${previewRegion.x.toFixed(4)},${previewRegion.y.toFixed(4)},${previewRegion.width.toFixed(4)},${previewRegion.height.toFixed(4)}`}
                    className="absolute border-2 border-brand bg-selected/30"
                    style={{
                      left: `${previewRegion.x * 100}%`,
                      top: `${previewRegion.y * 100}%`,
                      width: `${previewRegion.width * 100}%`,
                      height: `${previewRegion.height * 100}%`,
                    }}
                  />
                ) : null}
              </div>
              <div className="mt-1.5 flex items-center gap-2">
                <Button
                  variant="secondary"
                  size="xs"
                  disabled={!region}
                  onClick={() => onRegionChange(null)}
                >
                  {t("capture.region.clear")}
                </Button>
                {regionError ? (
                  <span role="alert" className="text-[11px] text-danger">
                    {t("capture.region.invalid")}
                  </span>
                ) : null}
              </div>
            </div>
          ) : null}

          <div className="mt-3 flex flex-wrap items-center gap-2">
            <Button
              variant="primary"
              size="sm"
              disabled={captureBusy || !screenshotsAvailable}
              onClick={onCapture}
              data-testid="capture-capture-button"
            >
              {captureBusy ? (
                <Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
              ) : (
                <Camera className="size-3.5" aria-hidden="true" />
              )}
              {captureBusy ? t("capture.capture.capturing") : t(CAPTURE_KEYS[mode])}
            </Button>
            {captureError ? (
              <p role="alert" className="text-xs text-danger" data-testid="capture-capture-error">
                {captureErrorLabel(t, captureError)}
              </p>
            ) : null}
          </div>
        </div>

        <div className="rounded-md border border-subtle bg-panel p-3 shadow-[var(--atrium-shadow-panel)]">
          <div className="flex flex-wrap items-center gap-2">
            <Video className="size-4 text-brand" aria-hidden="true" />
            <h2 className="text-xs font-semibold text-primary">{t("capture.video.title")}</h2>
            {!capabilities ? null : capabilities.video.available ? (
              <Badge variant="outline">
                {t("capture.video.caps", {
                  duration: formatDuration(capabilities.video.max_duration_ms),
                  width: capabilities.video.max_width,
                  height: capabilities.video.max_height,
                  fps: capabilities.video.max_fps,
                  size: formatBytes(capabilities.video.max_bytes),
                })}
              </Badge>
            ) : null}
          </div>
          {!capabilities ? null : !capabilities.video.available ? (
            <p className="mt-2 text-xs text-muted" data-testid="capture-video-unavailable">
              {t("capture.video.unavailable")}
            </p>
          ) : recording ? (
            <div className="mt-2 space-y-2">
              <p
                role="status"
                data-testid="capture-recording-status"
                className="inline-flex items-center gap-2 text-xs font-medium text-danger"
              >
                <span
                  data-testid="capture-recording-indicator"
                  aria-label={t("capture.video.indicator")}
                  className="inline-block size-2.5 rounded-full bg-danger"
                />
                {t("capture.video.recording", {
                  elapsed: formatDuration(recording.elapsedMs),
                })}
              </p>
              <div className="flex flex-wrap items-center gap-2">
                <Button
                  variant="primary"
                  size="xs"
                  disabled={videoBusy}
                  onClick={onStopVideo}
                >
                  {t("capture.video.stop")}
                </Button>
                <Button
                  variant="secondary"
                  size="xs"
                  disabled={videoBusy}
                  onClick={onCancelVideo}
                >
                  {t("capture.video.cancel")}
                </Button>
              </div>
            </div>
          ) : (
            <div className="mt-2 space-y-2">
              <label className="flex items-start gap-2 text-xs text-secondary">
                <input
                  type="checkbox"
                  checked={videoConsent}
                  onChange={(event) => onVideoConsentChange(event.target.checked)}
                  className="mt-0.5 size-3.5 accent-[var(--atrium-brand)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                />
                <span>{t("capture.video.consent")}</span>
              </label>
              <Button
                variant="secondary"
                size="xs"
                disabled={!videoConsent || videoBusy}
                onClick={onStartVideo}
                data-testid="capture-video-start"
              >
                <Video className="size-3" aria-hidden="true" />
                {t("capture.video.start")}
              </Button>
            </div>
          )}
          {videoError ? (
            <p role="alert" className="mt-2 text-xs text-danger" data-testid="capture-video-error">
              {captureErrorLabel(t, videoError)}
            </p>
          ) : null}
        </div>
      </div>
    </section>
  );
}

import * as React from "react";
import {
  AppWindow,
  Camera,
  CircleAlert,
  ImagePlus,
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
import { SCREENSHOT_IMPORT_ACCEPT, screenshotImportErrorKey } from "./screenshot-import";
import type {
  CaptureCapabilities,
  CaptureDisplaySource,
  CaptureMode,
  CaptureProvider,
  CaptureThumbnail,
  NormalizedRegion,
} from "./types";

/** Refresh cadence for live source thumbnail previews. */
export const CAPTURE_THUMBNAIL_REFRESH_MS = 2000;
/** Frontend defensive caps mirroring the Rust thumbnail limits. */
export const MAX_CAPTURE_THUMBNAIL_WIDTH = 480;
export const MAX_CAPTURE_THUMBNAIL_HEIGHT = 270;
const MAX_CAPTURE_THUMBNAIL_DATA_URL_LENGTH = 1_200_000;

interface SourceThumbnailState {
  dataUrl: string | null;
  error: boolean;
  width?: number;
  height?: number;
  capturedAt?: string;
}

function isUsableThumbnail(value: unknown, sourceId: string): value is CaptureThumbnail {
  if (!value || typeof value !== "object") return false;
  const candidate = value as Partial<CaptureThumbnail>;
  if (candidate.source_id !== sourceId) return false;
  if (candidate.mime !== undefined && candidate.mime !== "image/png") return false;
  if (typeof candidate.image_data_url !== "string") return false;
  const dataUrl = candidate.image_data_url;
  const marker = ";base64,";
  const markerIndex = dataUrl.indexOf(marker);
  if (
    !dataUrl.startsWith("data:image/") ||
    markerIndex <= "data:image/".length ||
    markerIndex + marker.length >= dataUrl.length ||
    dataUrl.length > MAX_CAPTURE_THUMBNAIL_DATA_URL_LENGTH
  ) {
    return false;
  }
  if (
    candidate.width !== undefined &&
    (typeof candidate.width !== "number" ||
      !Number.isFinite(candidate.width) ||
      candidate.width <= 0 ||
      candidate.width > MAX_CAPTURE_THUMBNAIL_WIDTH)
  ) {
    return false;
  }
  if (
    candidate.height !== undefined &&
    (typeof candidate.height !== "number" ||
      !Number.isFinite(candidate.height) ||
      candidate.height <= 0 ||
      candidate.height > MAX_CAPTURE_THUMBNAIL_HEIGHT)
  ) {
    return false;
  }
  if (
    candidate.size_bytes !== undefined &&
    (typeof candidate.size_bytes !== "number" ||
      !Number.isFinite(candidate.size_bytes) ||
      candidate.size_bytes < 0)
  ) {
    return false;
  }
  return true;
}

export interface CaptureSetupProps {
  /** Capture provider used for bounded live source thumbnails. */
  provider?: CaptureProvider;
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
  importBusy?: boolean;
  importError?: unknown;
  onImportFile?: (file: File) => void;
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
  provider,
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
  importBusy = false,
  importError = null,
  onImportFile,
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
  const importInputRef = React.useRef<HTMLInputElement | null>(null);
  const [drag, setDrag] = React.useState<{ start: Point; end: Point } | null>(null);
  const dragRef = React.useRef<{ start: Point; end: Point } | null>(null);
  dragRef.current = drag;

  const [thumbnails, setThumbnails] = React.useState<Record<string, SourceThumbnailState>>({});
  const [pageVisible, setPageVisible] = React.useState<boolean>(() =>
    typeof document === "undefined" ? true : !document.hidden,
  );

  React.useEffect(() => {
    if (typeof document === "undefined") return undefined;
    const handleVisibility = () => setPageVisible(!document.hidden);
    handleVisibility();
    document.addEventListener("visibilitychange", handleVisibility);
    return () => document.removeEventListener("visibilitychange", handleVisibility);
  }, []);

  const wantedKind: "screen" | "window" = mode === "window" ? "window" : "screen";
  const modeSources = React.useMemo(
    () => sources.filter((source) => source.kind === wantedKind),
    [sources, wantedKind],
  );
  const selectedSource = modeSources.find((source) => source.id === selectedSourceId) ?? null;
  const screenshotsAvailable = capabilities
    ? capabilities.screenshots && (mode !== "region" || capabilities.regions) && (mode !== "window" || capabilities.windows)
    : false;
  const unavailable = Boolean(capabilities && !capabilities.screenshots);
  const isUnavailable = unavailable || (mode === "region" && capabilities !== null && !capabilities.regions);
  const modeSourceIdsKey = React.useMemo(
    () => modeSources.map((source) => source.id).join(","),
    [modeSources],
  );
  const thumbnailsEnabled =
    Boolean(provider) &&
    typeof provider?.captureThumbnail === "function" &&
    !isUnavailable &&
    screenshotsAvailable &&
    !capabilitiesLoading &&
    !sourcesLoading &&
    !sourcesError &&
    modeSources.length > 0;

  React.useEffect(() => {
    if (!provider || !thumbnailsEnabled || !pageVisible) return undefined;
    const activeProvider = provider;
    const sourceIds = modeSources.map((source) => source.id);
    if (sourceIds.length === 0) return undefined;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout> | null = null;

    const markError = (sourceId: string) => {
      setThumbnails((previous) => {
        const existing = previous[sourceId];
        return {
          ...previous,
          [sourceId]: {
            ...(existing ?? { dataUrl: null, error: false }),
            dataUrl: existing?.dataUrl ?? null,
            error: true,
          },
        };
      });
    };

    const poll = async () => {
      if (disposed) return;
      await Promise.all(
        sourceIds.map(async (sourceId) => {
          if (disposed) return;
          try {
            const thumbnail = await activeProvider.captureThumbnail({ source_id: sourceId });
            if (disposed) return;
            if (!isUsableThumbnail(thumbnail, sourceId)) {
              markError(sourceId);
              return;
            }
            setThumbnails((previous) => ({
              ...previous,
              [sourceId]: {
                dataUrl: thumbnail.image_data_url,
                width: thumbnail.width,
                height: thumbnail.height,
                capturedAt: thumbnail.captured_at,
                error: false,
              },
            }));
          } catch {
            if (disposed) return;
            markError(sourceId);
          }
        }),
      );
      if (!disposed) {
        timer = setTimeout(() => {
          void poll();
        }, CAPTURE_THUMBNAIL_REFRESH_MS);
      }
    };

    void poll();
    return () => {
      disposed = true;
      if (timer !== null) {
        clearTimeout(timer);
        timer = null;
      }
    };
  }, [provider, thumbnailsEnabled, pageVisible, mode, modeSourceIdsKey]);

  const previewFor = (source: CaptureDisplaySource): string | null =>
    thumbnails[source.id]?.dataUrl ?? source.preview_data_url ?? null;
  const selectedPreviewUrl = selectedSource ? previewFor(selectedSource) : null;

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
              <ul role="list" aria-label={t("capture.sources.aria")} className="grid gap-2 sm:grid-cols-2">
                {modeSources.map((source) => {
                  const active = source.id === selectedSourceId;
                  const thumbnail = thumbnails[source.id];
                  const preview = previewFor(source);
                  const thumbnailState = thumbnail?.dataUrl
                    ? thumbnail.error
                      ? "stale"
                      : "live"
                    : preview
                      ? "static"
                      : "fallback";
                  return (
                    <li key={source.id}>
                      <button
                        type="button"
                        aria-pressed={active}
                        data-source-id={source.id}
                        onClick={() => onSelectSource(source.id)}
                        className={cn(
                          "flex w-full flex-col gap-1.5 rounded-sm border p-1.5 text-left text-xs transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                          active
                            ? "border-brand bg-selected text-primary"
                            : "border-default bg-panel-raised text-secondary hover:bg-hover hover:text-primary",
                        )}
                      >
                        <span
                          data-testid="capture-source-thumbnail"
                          data-source-id={source.id}
                          data-thumbnail-state={thumbnailState}
                          className="relative block aspect-video w-full overflow-hidden rounded-sm border border-subtle bg-canvas"
                        >
                          {preview ? (
                            <img
                              data-testid="capture-source-thumbnail-image"
                              data-source-id={source.id}
                              src={preview}
                              alt={t("capture.sources.thumbnailAlt", { title: source.title })}
                              draggable={false}
                              className="pointer-events-none absolute inset-0 h-full w-full select-none object-contain"
                            />
                          ) : (
                            <span
                              data-testid="capture-source-thumbnail-fallback"
                              className="flex h-full w-full flex-col items-center justify-center gap-1 px-2 text-center text-[10px] text-muted"
                            >
                              {source.kind === "screen" ? (
                                <Monitor className="size-4 text-brand" aria-hidden="true" />
                              ) : (
                                <AppWindow className="size-4 text-brand" aria-hidden="true" />
                              )}
                              <span className="max-w-full truncate">
                                {t("capture.sources.thumbnailUnavailable")}
                              </span>
                            </span>
                          )}
                        </span>
                        <span className="flex w-full min-w-0 items-center gap-2 px-0.5">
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
                        </span>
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
                {selectedPreviewUrl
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
                {selectedPreviewUrl && selectedSource ? (
                  <img
                    data-testid="capture-region-preview"
                    src={selectedPreviewUrl}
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

        <div
          data-testid="capture-import-panel"
          className="rounded-md border border-subtle bg-panel p-3 shadow-[var(--atrium-shadow-panel)]"
        >
          <div className="flex flex-wrap items-center gap-2">
            <ImagePlus className="size-4 text-brand" aria-hidden="true" />
            <h2 className="text-xs font-semibold text-primary">{t("capture.import.title")}</h2>
          </div>
          <p className="mt-1 text-xs text-secondary">{t("capture.import.hint")}</p>
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <input
              ref={importInputRef}
              id="capture-import-input"
              data-testid="capture-import-input"
              type="file"
              accept={SCREENSHOT_IMPORT_ACCEPT}
              aria-label={t("capture.import.inputLabel")}
              className="sr-only"
              disabled={importBusy || !onImportFile}
              onChange={(event) => {
                const file = event.target.files?.[0] ?? null;
                event.target.value = "";
                if (file && onImportFile) onImportFile(file);
              }}
            />
            <Button
              variant="secondary"
              size="xs"
              disabled={importBusy || !onImportFile}
              onClick={() => importInputRef.current?.click()}
              data-testid="capture-import-button"
            >
              {importBusy ? (
                <Loader2 className="size-3 animate-spin" aria-hidden="true" />
              ) : (
                <ImagePlus className="size-3" aria-hidden="true" />
              )}
              {importBusy ? t("capture.import.importing") : t("capture.import.button")}
            </Button>
          </div>
          {importError ? (
            <p
              role="alert"
              data-testid="capture-import-error"
              className="mt-2 text-xs text-danger"
            >
              {t(screenshotImportErrorKey(importError))}
            </p>
          ) : null}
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

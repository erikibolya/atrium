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
import { captureErrorLabel, toCaptureApiError } from "./errors";
import { useCaptureI18n } from "./i18n";
import {
  dragNormalizedRect,
  pointerToNormalized,
} from "./annotation-state";
import { isValidRegion, regionToPercent } from "./draft";
import { usesPortal, usesWindowsVideoPicker } from "./provider";
import { CaptureHotkeyControl } from "./CaptureHotkeyControl";
import type { useCaptureRecording } from "./useCaptureRecording";
import { displayPixels, dragFields, normalizedPixels, RegionCoordinates } from "./RegionCoordinates";
import { SCREENSHOT_IMPORT_ACCEPT, screenshotImportErrorKey } from "./screenshot-import";
import type {
  CaptureCapabilities,
  CaptureDisplaySource,
  CaptureMode,
  CaptureProvider,
  CaptureSnapshot,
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
  draftBusy?: boolean;
  captureError: unknown;
  onCapture: () => void;
  importBusy?: boolean;
  importError?: unknown;
  onImportFile?: (file: File) => void;
  region: NormalizedRegion | null;
  frozenScreen?: CaptureSnapshot | null;
  onDiscardPreview?: () => void;
  onRegionChange: (region: NormalizedRegion | null) => void;
  regionError: boolean;
  onRegionInvalid: () => void;
  videoConsent: boolean;
  onVideoConsentChange: (value: boolean) => void;
  recording: { startedAt: number; elapsedMs: number; durationMs: number; sourceName: string } | null;
  videoBusy: boolean;
  videoPhase?: ReturnType<typeof useCaptureRecording>["phase"];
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
  draftBusy = false,
  captureError,
  onCapture,
  importBusy = false,
  importError = null,
  onImportFile,
  region,
  frozenScreen,
  onDiscardPreview,
  onRegionChange,
  regionError,
  onRegionInvalid,
  videoConsent,
  onVideoConsentChange,
  recording,
  videoBusy,
  videoPhase,
  videoError,
  onStartVideo,
  onStopVideo,
  onCancelVideo,
}: CaptureSetupProps) {
  const { t, formatBytes, formatDuration } = useCaptureI18n();
  const pickerRef = React.useRef<HTMLDivElement | null>(null);
  const consentRef = React.useRef<HTMLInputElement>(null);
  const stopRef = React.useRef<HTMLButtonElement>(null);
  const previousPhase = React.useRef(videoPhase);
  const [showCancelled, setShowCancelled] = React.useState(false);
  React.useEffect(() => {
    // The recording hook outlives setup while the editor is open.
    const justCancelled = videoPhase === "cancelled" && previousPhase.current !== videoPhase;
    previousPhase.current = videoPhase;
    setShowCancelled(justCancelled);
    if (justCancelled || (videoPhase === "idle" && videoError)) {
      consentRef.current?.focus();
    } else if (videoPhase === "recording" && videoError) {
      stopRef.current?.focus();
    }
  }, [videoPhase, videoError]);
  const importInputRef = React.useRef<HTMLInputElement | null>(null);
  const [drag, setDrag] = React.useState<{ pointerId: number; start: Point; end: Point } | null>(null);

  const [thumbnails, setThumbnails] = React.useState<Record<string, SourceThumbnailState>>({});
  const [previewConsent, setPreviewConsent] = React.useState<CaptureDisplaySource[] | null>(null);
  const previewHint = React.useId();
  const [pageVisible, setPageVisible] = React.useState<boolean>(() =>
    typeof document === "undefined" ? true : !document.hidden,
  );

  React.useEffect(() => {
    if (typeof document === "undefined") return undefined;
    const handleVisibility = () => {
      if (document.hidden) setPreviewConsent(null);
      setPageVisible(!document.hidden);
    };
    handleVisibility();
    const hide = () => {
      setPreviewConsent(null);
      setThumbnails({});
      setDrag(null);
      setPageVisible(false);
    };
    document.addEventListener("visibilitychange", handleVisibility);
    window.addEventListener("pagehide", hide);
    window.addEventListener("pageshow", handleVisibility);
    return () => {
      document.removeEventListener("visibilitychange", handleVisibility);
      window.removeEventListener("pagehide", hide);
      window.removeEventListener("pageshow", handleVisibility);
    };
  }, []);

  const wantedKind: "screen" | "window" = mode === "window" ? "window" : "screen";
  const modeSources = React.useMemo(
    () => sources.filter((source) => source.kind === wantedKind),
    [sources, wantedKind],
  );
  const selectedSource = modeSources.find((source) => source.id === selectedSourceId) ?? null;
  const portal = usesPortal(capabilities);
  const windows = capabilities?.backend === "windows-gdi";
  const chooseScreen = portal && mode === "region" && !frozenScreen;
  const windowsRegion = windows && mode === "region";
  const pixels = windowsRegion ? displayPixels(selectedSource) :
    portal && mode === "region" && frozenScreen ? { width: frozenScreen.width, height: frozenScreen.height } : null;
  const size = pixels ?? selectedSource?.bounds;
  const sourceAspect = size ? size.width / size.height : 16 / 9;
  const [fields, setFields] = React.useState<ReturnType<typeof dragFields>>({});
  const normalized = pixels && normalizedPixels(fields, pixels);
  const validSelection = normalized && region && normalized.x === region.x && normalized.y === region.y &&
    normalized.width === region.width && normalized.height === region.height;
  const currentRegion = pixels && !validSelection ? null : region;
  const changeFields = (next: typeof fields) => {
    setFields(next);
    onRegionChange(pixels && normalizedPixels(next, pixels));
  };
  React.useLayoutEffect(() => {
    setDrag(null);
    setFields({});
  }, [provider, sources, selectedSource, mode, frozenScreen, pixels?.width, pixels?.height]);
  const screenshotsAvailable = capabilities
    ? capabilities.screenshots && (mode !== "region" || capabilities.regions) && (mode !== "window" || capabilities.windows)
    : false;
  const unavailable = Boolean(capabilities && !capabilities.screenshots);
  const canRecord = capabilities?.video.available === true;
  const windowsPicker = usesWindowsVideoPicker(capabilities);
  const setupBusy = videoBusy || captureBusy || importBusy || draftBusy;
  const videoDisabled = setupBusy || capabilitiesLoading || (!windowsPicker && (!selectedSource || sourcesLoading));
  const videoErrorLabel = () => {
    if (windowsPicker) {
      switch (toCaptureApiError(videoError).code) {
        case "invalid_source": return t("capture.windows.invalidSource");
        case "capture_failed": return t("capture.video.failed");
        case "capture_timeout": return t("capture.windows.timeout");
        case "capture_cancelled": return t("capture.windows.cancelled");
      }
    }
    return captureErrorLabel(t, videoError);
  };
  const modes = (["screen", "window", "region"] as const).filter(item =>
    item === "screen" ? !portal || capabilities?.regions :
      item === "window" ? capabilities?.windows : capabilities?.screenshots && capabilities.regions
  );
  // Source identifiers can be reused by the next provider or enumeration.
  React.useLayoutEffect(() => {
    setThumbnails({});
  }, [provider, sources, windows]);
  const thumbnailsAvailable =
    !portal &&
    Boolean(provider) &&
    typeof provider?.captureThumbnail === "function" &&
    screenshotsAvailable &&
    !recording && !videoBusy &&
    !capabilitiesLoading &&
    !sourcesLoading &&
    !sourcesError &&
    modeSources.length > 0;
  const canPreview = thumbnailsAvailable && pageVisible && !!selectedSource && !capabilitiesError &&
    (!windowsRegion || !!pixels);
  // Consent belongs to this provider, enumeration, mode and selection. Check
  // identity during render so a changed source cannot trigger even one poll.
  const previewSources = React.useMemo(
    () => windows ? (selectedSource ? [selectedSource] : []) : modeSources,
    [windows, selectedSource, modeSources, provider, mode, pixels?.width, pixels?.height],
  );
  const thumbnailsEnabled = windows ? canPreview && previewConsent === previewSources : thumbnailsAvailable;
  React.useLayoutEffect(() => {
    if (!windows || !thumbnailsEnabled) setPreviewConsent(null);
    if (windows && !thumbnailsEnabled) setThumbnails({});
  }, [windows, thumbnailsEnabled]);

  React.useLayoutEffect(() => {
    if (!provider || !thumbnailsEnabled || !pageVisible) return undefined;
    const activeProvider = provider;
    const sourceIds = previewSources.map((source) => source.id);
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
            dataUrl: windows ? null : existing?.dataUrl ?? null,
            error: true,
          },
        };
      });
    };

    const poll = async () => {
      if (disposed || (windows && document.hidden)) return;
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
  }, [provider, thumbnailsEnabled, pageVisible, mode, previewSources, windows]);

  const previewFor = (source: CaptureDisplaySource): string | null =>
    windows
      ? thumbnailsEnabled && source === selectedSource ? thumbnails[source.id]?.dataUrl ?? null : null
      : thumbnails[source.id]?.dataUrl ?? source.preview_data_url ?? null;
  const selectedPreviewUrl = (windows ? null : frozenScreen?.image_data_url) ?? (selectedSource ? previewFor(selectedSource) : null);

  const pickerPoint = (clientX: number, clientY: number): Point | null => {
    const rect = pickerRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0 || rect.height <= 0 ||
      ![rect.left, rect.top, rect.width, rect.height, clientX, clientY].every(Number.isFinite)) return null;
    return pointerToNormalized(rect, clientX, clientY);
  };

  const handlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || drag || setupBusy || !selectedSource || sourcesLoading || capabilitiesLoading) return;
    const start = pickerPoint(event.clientX, event.clientY);
    setFields({});
    onRegionChange(null);
    if (!start) return onRegionInvalid();
    setDrag({ pointerId: event.pointerId, start, end: start });
    try {
      event.currentTarget.setPointerCapture(event.pointerId);
    } catch {
      // jsdom pointer capture may be unavailable.
    }
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!drag || drag.pointerId !== event.pointerId) return;
    const end = pickerPoint(event.clientX, event.clientY);
    setDrag(end ? { ...drag, end } : null);
  };

  const handlePointerUp = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!drag || drag.pointerId !== event.pointerId) return;
    setDrag(null);
    const end = pickerPoint(event.clientX, event.clientY);
    if (!end) return onRegionInvalid();
    const rect = dragNormalizedRect(drag.start, end);
    if (pixels) {
      const next = dragFields(rect, pixels);
      if (isValidRegion(rect) && normalizedPixels(next, pixels)) changeFields(next);
      else onRegionInvalid();
      return;
    }
    if (isValidRegion(rect) && rect.width > 0.001 && rect.height > 0.001) {
      onRegionChange(rect);
    } else {
      onRegionInvalid();
    }
  };

  const previewRegion = drag ? dragNormalizedRect(drag.start, drag.end) : currentRegion;
  const selectedPercent = currentRegion ? regionToPercent(currentRegion) : null;

  if (recording) {
    // Keep stop/cancel visible even on short screens or when the provider
    // loses access to the current source after recording has begun.
    return (
      <section
        aria-label={t("capture.video.title")}
        className="min-h-0 flex-1 overflow-auto bg-canvas p-4"
        data-testid="capture-setup"
      >
        <div className="mx-auto max-w-3xl space-y-3 rounded-md border border-subtle bg-panel p-3">
          <p role="status" data-testid="capture-recording-status" className="flex flex-wrap items-center gap-2 text-sm font-medium">
            <span
              data-testid="capture-recording-indicator"
              aria-label={t("capture.video.indicator")}
              className="inline-block size-2.5 rounded-full bg-danger"
            />
            {videoPhase === "stopping" || videoPhase === "cancelling" ? (
              <span>{t(videoPhase === "stopping" ? "capture.video.stopping" : "capture.video.cancelling")}</span>
            ) : <span aria-live="off" className="tabular-nums text-danger">
              {t("capture.video.recording", { elapsed: formatDuration(recording.elapsedMs) })}
            </span>}
            <span aria-live="off" className="tabular-nums text-secondary">
              {t("capture.video.remaining", {
                remaining: formatDuration(Math.ceil((recording.durationMs - recording.elapsedMs) / 1000) * 1000),
              })}
            </span>
            <span className="min-w-0 truncate" title={recording.sourceName}>{recording.sourceName}</span>
          </p>
          <div className="flex flex-wrap items-center gap-2">
            <Button ref={stopRef} autoFocus size="sm" disabled={videoBusy} onClick={onStopVideo}>
              {t("capture.video.stop")}
            </Button>
            <Button variant="secondary" size="sm" disabled={videoBusy} onClick={onCancelVideo}>
              {t("capture.video.cancel")}
            </Button>
          </div>
          {videoError ? (
            <p role="alert" className="text-sm text-danger" data-testid="capture-video-error">
              {t("capture.video.stopUnconfirmed")}
            </p>
          ) : null}
        </div>
      </section>
    );
  }

  return (
    <section
      aria-label={t("capture.setup.title")}
      data-testid="capture-setup"
      className="flex min-h-0 flex-1 flex-col overflow-auto bg-canvas p-4"
    >
      <div className="mx-auto flex w-full max-w-3xl shrink-0 flex-col gap-3">
        <div>
          <h2 className="text-base font-semibold text-primary">{t("capture.setup.title")}</h2>
          {!unavailable && <p className="mt-1 text-sm text-secondary">
            {t(windowsPicker ? "capture.windows.screenshotHint" : portal ? "capture.portal.hint" : "capture.setup.subtitle")}
          </p>}
        </div>

        {windows && provider?.hotkey && <CaptureHotkeyControl hotkey={provider.hotkey} />}
        {(!unavailable || (canRecord && !windowsPicker)) && (
        <div className="rounded-md border border-subtle bg-panel p-3 shadow-[var(--atrium-shadow-panel)]">
          {modes.length > 1 && <div className="mb-3 flex flex-wrap items-center gap-2">
            <span id="capture-mode-label" className="text-xs font-semibold uppercase tracking-wide text-muted">
              {t("capture.mode.label")}
            </span>
            <div role="group" aria-labelledby="capture-mode-label" className="inline-flex flex-wrap rounded-sm border border-subtle bg-toolbar p-0.5">
              {modes.map((item) => {
                const active = mode === item;
                return (
                  <button
                    key={item}
                    type="button"
                    aria-pressed={active}
                    data-mode={item}
                    disabled={setupBusy}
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
          </div>}

          <div>
            {windows && screenshotsAvailable && !sourcesError && (
              <Button size="xs" variant="secondary" className="mb-2"
                disabled={setupBusy || sourcesLoading || capabilitiesLoading}
                onClick={() => {
                  setPreviewConsent(null);
                  setThumbnails({});
                  setDrag(null);
                  setFields({});
                  onRetrySources();
                }}>
                <RefreshCw className="size-3" aria-hidden="true" />
                {t("capture.sources.refresh")}
              </Button>
            )}
            {windows && canPreview && (
              <div className="mb-2 flex flex-wrap items-center gap-2 text-xs text-secondary">
                <Button size="xs" variant="secondary" aria-describedby={previewHint}
                  onClick={() => setPreviewConsent(thumbnailsEnabled ? null : previewSources)}>
                  {t(thumbnailsEnabled ? "capture.preview.stop" : "capture.preview.start")}
                </Button>
                <span id={previewHint}>{t(windowsRegion ? "capture.region.previewHint" : "capture.preview.hint")}</span>
              </div>
            )}
            {!portal && <h2 className="mb-1.5 text-xs font-semibold uppercase tracking-wide text-muted">
              {t("capture.sources.aria")}
            </h2>}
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
            ) : sourcesLoading ? (
              <p role="status" className="flex items-center gap-2 text-xs text-secondary">
                <Loader2 className="size-3.5 animate-spin text-brand" aria-hidden="true" />
                {t("capture.sources.loading")}
              </p>
            ) : sourcesError ? (
              <div role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1.5 text-xs text-danger">
                <p>{t("capture.sources.error")}</p>
                <Button variant="secondary" size="xs" className="mt-1" disabled={setupBusy} onClick={onRetrySources}>
                  <RefreshCw className="size-3" aria-hidden="true" />
                  {t("capture.sources.retry")}
                </Button>
              </div>
            ) : modeSources.length === 0 ? (
              <p className="text-xs text-muted" data-testid="capture-sources-empty">
                {t("capture.sources.empty")}
              </p>
            ) : portal ? (
              chooseScreen ? <p className="text-sm text-secondary">{t("capture.portal.cropHint")}</p> : null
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
                        disabled={setupBusy}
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
                              className="flex h-full w-full flex-col items-center justify-center gap-1 px-2 text-center text-xs text-muted"
                            >
                              {source.kind === "screen" ? (
                                <Monitor className="size-4 text-brand" aria-hidden="true" />
                              ) : (
                                <AppWindow className="size-4 text-brand" aria-hidden="true" />
                              )}
                              <span className="max-w-full truncate">
                                {t(windows && (!active || !thumbnailsEnabled) ? "capture.preview.off" : "capture.sources.thumbnailUnavailable")}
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
                            <span className="block truncate font-mono text-xs text-muted">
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

          {windowsRegion && selectedSource && !pixels && (
            <div role="alert" className="mt-2 flex flex-wrap items-center gap-2 text-xs text-danger">
              {t("capture.region.badSize")}
              <Button variant="secondary" size="xs" disabled={setupBusy} onClick={onRetrySources}>
                {t("capture.sources.retry")}
              </Button>
            </div>
          )}
          {mode === "region" && screenshotsAvailable && !chooseScreen && (!windowsRegion || pixels) ? (
            <div className="mt-3 rounded-sm border border-subtle bg-panel-raised p-2">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="text-xs font-semibold text-primary">{t("capture.region.title")}</h3>
                <span role="status" className="font-mono text-xs text-secondary">
                  {selectedPercent && <span data-testid="capture-region-summary">
                    {pixels && t("capture.region.pixels", fields)}
                    {(!pixels || (selectedPercent.width > 0 && selectedPercent.height > 0)) &&
                      `${pixels ? " · " : ""}${t("capture.region.selected", selectedPercent)}`}
                  </span>}
                </span>
              </div>
              {pixels ? (
                <RegionCoordinates fields={fields} size={pixels} frozen={portal} onChange={changeFields}
                  disabled={setupBusy || !!drag || sourcesLoading || capabilitiesLoading} />
              ) : <p className="mt-0.5 text-xs text-muted">
                {selectedPreviewUrl
                  ? t("capture.region.hint")
                  : t("capture.region.previewMissing")}
              </p>}
              {/* Pointer coordinates and the overlay must share the source's full
                  content box. Letterboxing inside a 16:9 picker shifts the crop. */}
              <div
                ref={pickerRef}
                role="group"
                aria-label={t("capture.region.aria")}
                data-testid="capture-region-picker"
                tabIndex={pixels ? undefined : 0}
                onPointerDown={handlePointerDown}
                onPointerMove={handlePointerMove}
                onPointerUp={handlePointerUp}
                onPointerCancel={event => { if (drag?.pointerId === event.pointerId) setDrag(null); }}
                onLostPointerCapture={event => { if (drag?.pointerId === event.pointerId) setDrag(null); }}
                className="relative mx-auto mt-2 w-full cursor-crosshair touch-none overflow-hidden rounded-sm bg-canvas ring-1 ring-default focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                style={{ aspectRatio: sourceAspect, maxWidth: `calc(min(48dvh, 30rem) * ${sourceAspect})` }}
              >
                {selectedPreviewUrl && selectedSource ? (
                  <img
                    data-testid="capture-region-preview"
                    src={selectedPreviewUrl}
                    alt={selectedSource.title}
                    draggable={false}
                    className="pointer-events-none absolute inset-0 h-full w-full select-none object-fill"
                  />
                ) : (
                  <div className="pointer-events-none absolute inset-0 flex items-center justify-center p-2 text-center text-xs text-muted">
                    {selectedSource ? selectedSource.title : t("capture.sources.empty")}
                  </div>
                )}
                {previewRegion ? (
                  <div
                    data-testid="capture-region-selection"
                    data-region={`${previewRegion.x.toFixed(4)},${previewRegion.y.toFixed(4)},${previewRegion.width.toFixed(4)},${previewRegion.height.toFixed(4)}`}
                    className={cn("absolute bg-selected/30", pixels ? "inset-ring-2 inset-ring-brand" : "border-2 border-brand")}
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
                  disabled={setupBusy || !!drag || (pixels ? !Object.keys(fields).length : !region)}
                  onClick={() => changeFields({})}
                >
                  {t("capture.region.clear")}
                </Button>
                {frozenScreen && <Button variant="secondary" size="xs" disabled={setupBusy} onClick={onDiscardPreview}>
                  {t("capture.portal.discard")}
                </Button>}
                {regionError ? (
                  <span role="alert" className="text-xs text-danger">
                    {t(pixels ? "capture.region.emptyDrag" : "capture.region.invalid")}
                  </span>
                ) : null}
              </div>
            </div>
          ) : null}

          {!unavailable && <div className="mt-3 flex flex-wrap items-center gap-2">
            <Button
              variant="primary"
              size="sm"
              disabled={setupBusy || !screenshotsAvailable || capabilitiesLoading || sourcesLoading || (portal && !selectedSource) ||
                ((windowsRegion || !!pixels) && (!validSelection || !!sourcesError || !!capabilitiesError || !!drag))}
              onClick={onCapture}
              data-testid="capture-capture-button"
            >
              {captureBusy ? (
                <Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
              ) : (
                <Camera className="size-3.5" aria-hidden="true" />
              )}
              {captureBusy ? t("capture.capture.capturing") : t(chooseScreen ? "capture.portal.choose" : CAPTURE_KEYS[mode])}
            </Button>
            {captureError ? (
              <p role="alert" className="text-xs text-danger" data-testid="capture-capture-error">
                {captureErrorLabel(t, captureError)}
              </p>
            ) : null}
          </div>}
        </div>
        )}

        <div
          data-testid="capture-import-panel"
          className="rounded-md border border-subtle bg-panel p-3 shadow-[var(--atrium-shadow-panel)]"
        >
          <div className="flex flex-wrap items-center gap-2">
            <ImagePlus className="size-4 text-brand" aria-hidden="true" />
            <h2 className="text-sm font-semibold text-primary">{t("capture.import.title")}</h2>
          </div>
          <p className="mt-1 text-sm text-secondary">{t("capture.import.hint")}</p>
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <input
              ref={importInputRef}
              id="capture-import-input"
              data-testid="capture-import-input"
              type="file"
              accept={SCREENSHOT_IMPORT_ACCEPT}
              aria-label={t("capture.import.inputLabel")}
              className="sr-only"
              tabIndex={-1}
              disabled={setupBusy || !onImportFile}
              onChange={(event) => {
                const file = event.target.files?.[0] ?? null;
                event.target.value = "";
                if (file && onImportFile) onImportFile(file);
              }}
            />
            <Button
              variant={unavailable ? "primary" : "secondary"}
              size="sm"
              disabled={setupBusy || !onImportFile}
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

        {capabilities && (unavailable || !canRecord) && (
          <div role="status" className="flex items-start gap-2 text-xs leading-relaxed text-secondary">
            <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
            <div>
              {unavailable && <p data-testid="capture-unavailable">{t(portal ? "capture.portal.unavailable" : "capture.sources.unavailable")}</p>}
              {!canRecord && (!portal || !unavailable) && <p data-testid="capture-video-unavailable">{t(portal ? "capture.portal.codecs" : "capture.video.unavailable")}</p>}
              {portal && <Button variant="secondary" size="xs" className="mt-1" disabled={setupBusy} onClick={onRetrySources}>
                <RefreshCw className="size-3" aria-hidden="true" />
                {t("capture.sources.retry")}
              </Button>}
            </div>
          </div>
        )}

        {canRecord && capabilities && (windowsPicker || mode !== "region") && (
          <div className="rounded-md border border-subtle bg-panel p-3 shadow-[var(--atrium-shadow-panel)]">
            <div className="flex flex-wrap items-center gap-2">
              <Video className="size-4 text-brand" aria-hidden="true" />
              <h2 className="text-sm font-semibold text-primary">{t("capture.video.title")}</h2>
              <Badge variant="outline" className="whitespace-normal">
                {t("capture.video.caps", {
                  duration: formatDuration(capabilities.video.max_duration_ms),
                  width: capabilities.video.max_width,
                  height: capabilities.video.max_height,
                  fps: capabilities.video.max_fps,
                  size: formatBytes(capabilities.video.max_bytes),
                })}
              </Badge>
            </div>
            <div className="mt-2 space-y-2">
              {windowsPicker && <p className="text-sm text-secondary">{t("capture.windows.hint")}</p>}
              <div role="status" className="text-sm text-secondary empty:sr-only">
                {showCancelled && videoPhase === "cancelled" && t("capture.video.cancelled")}
              </div>
              <label className="flex items-start gap-2 text-xs text-secondary">
                <input
                  ref={consentRef}
                  type="checkbox"
                  checked={videoConsent}
                  disabled={videoDisabled}
                  onChange={(event) => {
                    setShowCancelled(false);
                    onVideoConsentChange(event.target.checked);
                  }}
                  className="mt-0.5 size-3.5 accent-[var(--atrium-brand)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                />
                <span>{t(windowsPicker ? "capture.windows.consent" : portal ? "capture.portal.videoConsent" : "capture.video.consent")}</span>
              </label>
              <Button
                variant="secondary"
                size="xs"
                disabled={!videoConsent || videoDisabled}
                onClick={onStartVideo}
                data-testid="capture-video-start"
              >
                <Video className="size-3" aria-hidden="true" />
                <span aria-live="polite">
                  {videoPhase === "starting"
                    ? t(windowsPicker ? "capture.windows.starting" : portal ? "capture.portal.starting" : "capture.video.starting")
                    : t("capture.video.start")}
                </span>
              </Button>
            </div>
            {videoError ? (
              <p role="alert" className="mt-2 text-xs text-danger" data-testid="capture-video-error">
                {videoErrorLabel()}
              </p>
            ) : null}
          </div>
        )}
      </div>
    </section>
  );
}

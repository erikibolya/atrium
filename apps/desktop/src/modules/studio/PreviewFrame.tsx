import * as React from "react";
import { AlertTriangle, ImageOff, Loader2, RotateCw, ShieldCheck, Wrench } from "lucide-react";
import { Button, cn } from "@atrium/ui";
import { localizedError } from "./errors";
import { useStudioI18n } from "./i18n";
import {
  PREVIEW_CSP,
  PREVIEW_REFERRER_POLICY,
  PREVIEW_SANDBOX,
  sanitizePreviewUrl,
} from "./preview";
import type { DesignVariantState, PreviewLoader } from "./types";
import { LOCAL_PREVIEW_CSP } from "./protected-preview";
import { PreviewViewport, type PreviewViewportProps } from "./PreviewViewport";

export interface PreviewFrameProps {
  viewport?: PreviewViewportProps;
  loadPreview?: PreviewLoader;
  artifacts?: unknown;
  /** `preview` renders the sanitized P4-07 HTML preview iframe; `screenshot` renders the image. */
  mode?: "preview" | "screenshot";
  /** Preview or screenshot URL from the P4-07 preview endpoint (never raw stored HTML). */
  src: string | null;
  variantName: string;
  variantState: DesignVariantState;
  hasPreviewArtifact?: boolean;
  hasScreenshotArtifact?: boolean;
  /** P4-07 artifact health state (`missing`, `corrupt`, `expired`, ...) when known. */
  artifactState?: string;
  canRebuild?: boolean;
  onRequestRebuild?: () => void | Promise<void>;
  rebuildBusy?: boolean;
  rebuildBlocked?: string;
  rebuildError?: unknown;
  loading?: "eager" | "lazy";
  className?: string;
}

type LoadStatus = "loading" | "loaded" | "error";

/**
 * Sandboxed variant preview / screenshot surface. The iframe is always maximally restricted:
 * empty `sandbox` (no `allow-scripts`, no `allow-same-origin`, no forms/popups/navigation),
 * `referrerPolicy="no-referrer"`, defense-in-depth CSP attribute, and only URLs passing
 * `sanitizePreviewUrl`. Missing artifacts show a typed recovery state with P4-07 rebuild request;
 * a blank or fabricated variant is never rendered.
 */
export function PreviewFrame({
  viewport,
  loadPreview,
  artifacts,
  mode = "preview",
  src,
  variantName,
  variantState,
  hasPreviewArtifact = true,
  hasScreenshotArtifact = true,
  artifactState,
  canRebuild = false,
  onRequestRebuild,
  rebuildBusy = false,
  rebuildBlocked,
  rebuildError,
  loading = "eager",
  className,
}: PreviewFrameProps) {
  const i18n = useStudioI18n();
  const { t } = i18n;
  const safeSrc = sanitizePreviewUrl(src);
  const artifactPresent = mode === "preview" ? hasPreviewArtifact : hasScreenshotArtifact;
  const [status, setStatus] = React.useState<LoadStatus>("loading");
  const [attempt, setAttempt] = React.useState(0);
  const [objectUrl, setObjectUrl] = React.useState<string>();
  const csp = loadPreview ? LOCAL_PREVIEW_CSP : PREVIEW_CSP;
  // The iframe error event does not reliably reach React's delegated listeners.
  const observeFrame = React.useCallback((node: HTMLIFrameElement | null) => {
    if (!node) return;
    const failed = () => setStatus("error");
    node.addEventListener("error", failed);
    return () => node.removeEventListener("error", failed);
  }, []);

  React.useEffect(() => {
    setStatus("loading");
    setAttempt(0);
  }, [safeSrc, mode]);

  React.useEffect(() => {
    setObjectUrl(undefined);
    if (!loadPreview || !safeSrc || !artifactPresent || variantState === "pending") return;
    let active = true;
    let url: string | undefined;
    void loadPreview(safeSrc, mode, artifacts).then((blob) => {
      if (!active) return;
      url = URL.createObjectURL(blob);
      setObjectUrl(url);
    }).catch(() => {
      if (active) setStatus("error");
    });
    return () => {
      active = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [safeSrc, mode, attempt, loadPreview, artifactPresent, variantState, artifacts]);

  if (variantState === "pending") {
    return (
      <div
        data-preview-state="pending"
        role="status"
        className={cn(
          "flex h-full min-h-40 w-full flex-col items-center justify-center gap-2 bg-panel p-4 text-center text-xs text-secondary",
          className,
        )}
      >
        <Loader2 className="size-4 text-muted motion-reduce:animate-none" aria-hidden="true" />
        <p className="font-medium text-primary">{t("studio.preview.pendingTitle")}</p>
        <p className="max-w-xs text-muted">{t("studio.preview.pendingBody")}</p>
      </div>
    );
  }

  if (!artifactPresent || !safeSrc) {
    const reason = !safeSrc && artifactPresent ? "invalid_url" : "missing_artifact";
    return (
      <div
        data-preview-state="missing"
        data-preview-reason={reason}
        role="status"
        className={cn(
          "flex h-full min-h-40 w-full flex-col items-center justify-center-safe gap-2 overflow-auto bg-panel p-4 text-center",
          className,
        )}
      >
        <ImageOff className="size-5 text-warning" aria-hidden="true" />
        <p className="text-xs font-semibold text-primary">
          {mode === "screenshot"
            ? t("studio.preview.screenshotMissing")
            : t("studio.preview.missingTitle")}
        </p>
        <p className="max-w-sm text-xs leading-relaxed text-secondary">
          {reason === "invalid_url" ? t("studio.preview.invalidUrl") : t("studio.preview.missingBody")}
        </p>
        {artifactState ? (
          <p
            data-preview-artifact-state={artifactState}
            className="rounded-sm border border-warning-border bg-warning-bg px-1.5 py-0.5 font-mono text-sm text-warning"
          >
            {t("studio.preview.artifactState", { state: artifactState })}
          </p>
        ) : null}
        <RebuildAction
          canRebuild={canRebuild}
          onRequestRebuild={onRequestRebuild}
          rebuildBusy={rebuildBusy}
          rebuildBlocked={rebuildBlocked}
          rebuildError={rebuildError}
          i18n={i18n}
        />
      </div>
    );
  }

  if (status === "error") {
    return (
      <div
        data-preview-state="error"
        role="alert"
        className={cn(
          "flex h-full min-h-40 w-full flex-col items-center justify-center gap-2 bg-panel p-4 text-center",
          className,
        )}
      >
        <AlertTriangle className="size-5 text-danger" aria-hidden="true" />
        <p className="text-xs font-semibold text-primary">{t("studio.preview.error")}</p>
        <div className="flex flex-wrap items-center justify-center gap-1.5">
          <Button
            variant="secondary"
            size="xs"
            onClick={() => {
              setObjectUrl(undefined);
              setStatus("loading");
              setAttempt((value) => value + 1);
            }}
            className="motion-reduce:transition-none"
          >
            <RotateCw className="size-3" aria-hidden="true" />
            {t("studio.preview.retry")}
          </Button>
          {canRebuild && onRequestRebuild ? (
            <RebuildAction
              canRebuild={canRebuild}
              onRequestRebuild={onRequestRebuild}
              rebuildBusy={rebuildBusy}
              rebuildBlocked={rebuildBlocked}
              rebuildError={rebuildError}
              i18n={i18n}
            />
          ) : null}
        </div>
        <p className="text-xs text-muted">{t("studio.preview.unavailable")}</p>
      </div>
    );
  }

  const frameTitle =
    mode === "screenshot"
      ? t("studio.preview.screenshotTitle", { name: variantName })
      : t("studio.preview.frameTitle", { name: variantName });

  const mediaSrc = loadPreview ? objectUrl : safeSrc;
  const media = !mediaSrc ? null : mode === "screenshot" ? (
    <img
      key={attempt}
      onLoad={() => setStatus("loaded")}
      onError={() => setStatus("error")}
      src={mediaSrc}
      alt={frameTitle}
      loading={loading}
      draggable={false}
      data-preview-screenshot="true"
      className="h-full w-full object-contain"
    />
  ) : (
    <iframe
      key={attempt}
      ref={observeFrame}
      onLoad={() => setStatus("loaded")}
      {...{ csp }}
      src={mediaSrc}
      title={frameTitle}
      sandbox={PREVIEW_SANDBOX}
      referrerPolicy={PREVIEW_REFERRER_POLICY}
      loading={loading}
      data-preview-frame="true"
      data-preview-csp={csp}
      data-preview-sandbox="strict"
      className="h-full w-full border-0 bg-canvas"
    />
  );
  // Keep the loading indicator, warnings and recovery controls at UI scale.
  return (
    <div
      data-preview-state={status === "loaded" ? "loaded" : "loading"}
      data-preview-media={mode}
      className={cn("relative h-full min-h-40 w-full overflow-hidden bg-canvas", className)}
    >
      {viewport ? <PreviewViewport {...viewport}>{media}</PreviewViewport> : media}
      {status === "loading" ? (
        <div className="pointer-events-none absolute inset-x-0 bottom-0 flex items-center justify-between gap-2 bg-panel-raised/90 px-2 py-1 text-xs text-secondary">
          <span role="status" className="inline-flex items-center gap-1">
            <Loader2 className="size-3 text-muted motion-reduce:animate-none" aria-hidden="true" />
            {t("studio.preview.loading")}
          </span>
        </div>
      ) : null}
      {mode === "preview" ? (
        <div className="pointer-events-none absolute bottom-0 right-0 flex items-center gap-1 bg-panel-raised/90 px-1.5 py-0.5 text-xs text-muted">
          <ShieldCheck className="size-3 text-success" aria-hidden="true" />
          <span>{t("studio.preview.sandboxNote")}</span>
        </div>
      ) : null}
    </div>
  );
}

function RebuildAction({
  canRebuild,
  onRequestRebuild,
  rebuildBusy,
  rebuildBlocked,
  rebuildError,
  i18n,
}: {
  canRebuild: boolean;
  onRequestRebuild?: () => void | Promise<void>;
  rebuildBusy: boolean;
  rebuildBlocked?: string;
  rebuildError?: unknown;
  i18n: ReturnType<typeof useStudioI18n>;
}) {
  const { t } = i18n;
  if (!onRequestRebuild || !canRebuild) {
    return (
      <p className="max-w-xs text-xs text-muted">
        {canRebuild ? t("common.error.rebuildUnavailable") : t("studio.preview.rebuildNeedsWrite")}
      </p>
    );
  }
  if (rebuildBlocked) return <p className="max-w-xs text-xs text-warning">{rebuildBlocked}</p>;
  return (
    <div className="grid justify-items-center gap-1">
      <Button
        variant="secondary"
        size="xs"
        disabled={rebuildBusy}
        onClick={() => void onRequestRebuild()}
        data-preview-rebuild="true"
        className="motion-reduce:transition-none"
      >
        <Wrench className="size-3" aria-hidden="true" />
        {rebuildBusy ? t("studio.preview.rebuilding") : t("studio.preview.rebuild")}
      </Button>
      {rebuildError ? (
        <p role="alert" className="max-w-xs text-sm text-danger">
          {t("studio.preview.rebuildError")} {localizedError(i18n, rebuildError)}
        </p>
      ) : null}
    </div>
  );
}

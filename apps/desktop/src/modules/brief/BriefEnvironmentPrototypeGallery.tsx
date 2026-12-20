import * as React from "react";
import {
  useVirtualizer,
  type Rect,
  type Virtualizer,
} from "@tanstack/react-virtual";
import {
  Code2,
  Copy,
  Download,
  ExternalLink,
  Maximize2,
  Monitor,
  RefreshCw,
  Smartphone,
} from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Panel,
  PanelBody,
  PanelHeader,
  Select,
  cn,
} from "@atrium/ui";

import type { BriefScreenSpec, BriefSpecNode } from "./types";
import {
  PROTOTYPE_PREVIEW_MAX_BYTES,
  buildPrototypeFrameUrl,
  buildPrototypeSrcDoc,
  prototypeHtmlBytes,
  safeHttpUrl,
  type WorkspaceSectionProps,
} from "./workspace";
import { renderWireframeHtml } from "./wireframe";

const LIST_ROW_HEIGHT = 56;
const LIST_FALLBACK_HEIGHT = 520;
const LIST_FALLBACK_WIDTH = 300;

type CopyStatus = "idle" | "copied" | "failed";

/**
 * Virtualizer rect observer with a deterministic fallback for environments without layout (jsdom),
 * where clientHeight/getBoundingClientRect both report zero. Real browsers always report the
 * measured scroll element size.
 */
function observeGalleryListRect(
  instance: Virtualizer<HTMLDivElement, HTMLDivElement>,
  cb: (rect: Rect) => void,
): () => void {
  const element = instance.scrollElement;
  if (!element) return () => {};
  const report = () => {
    const bounds = element.getBoundingClientRect();
    const height = element.clientHeight || bounds.height || LIST_FALLBACK_HEIGHT;
    const width = element.clientWidth || bounds.width || LIST_FALLBACK_WIDTH;
    cb({ width: Math.round(width), height: Math.round(height) });
  };
  report();
  if (typeof ResizeObserver !== "undefined") {
    const observer = new ResizeObserver(report);
    observer.observe(element);
    return () => observer.disconnect();
  }
  if (typeof window !== "undefined") {
    window.addEventListener("resize", report);
    return () => window.removeEventListener("resize", report);
  }
  return () => {};
}

function screenMatchesQuery(screen: BriefScreenSpec, needle: string): boolean {
  if (!needle) return true;
  const haystack: Array<string | undefined> = [
    screen.title,
    screen.route,
    screen.book_slug,
    screen.page_slug,
    screen.summary,
    ...(screen.source_refs ?? []).map((ref) => ref.label),
  ];
  return haystack.some((part) => (part ?? "").toLocaleLowerCase().includes(needle));
}

function filterScreens(
  screens: BriefScreenSpec[],
  query: string,
  appFilter: string,
): BriefScreenSpec[] {
  const needle = query.trim().toLocaleLowerCase();
  return screens.filter(
    (screen) =>
      (!appFilter || screen.app_key === appFilter) && screenMatchesQuery(screen, needle),
  );
}

function fileNameForScreen(screen: BriefScreenSpec): string {
  const safe = (screen.id || screen.title || "screen")
    .replace(/[^a-z0-9._-]+/gi, "-")
    .replace(/^-+|-+$/g, "");
  return `${safe || "screen"}.html`;
}

/** v2 Brief prototype gallery: searchable virtualized screen list, wireframe preview and export. */
export function BriefEnvironmentPrototypeGallery({
  workspace,
  t,
}: WorkspaceSectionProps) {
  const screens = (Array.isArray(workspace.screens) ? workspace.screens : []).filter(
    (screen) => Boolean(screen && typeof screen === "object" && typeof screen.id === "string"),
  );
  const [query, setQuery] = React.useState("");
  const [appFilter, setAppFilter] = React.useState("");
  const [selectedId, setSelectedId] = React.useState<string | null>(null);
  const [viewport, setViewport] = React.useState<"desktop" | "mobile">("desktop");
  const [reloadKey, setReloadKey] = React.useState(0);
  const [fullscreenOpen, setFullscreenOpen] = React.useState(false);
  const [showCode, setShowCode] = React.useState(false);
  const [copyStatus, setCopyStatus] = React.useState<CopyStatus>("idle");
  const listRef = React.useRef<HTMLDivElement | null>(null);

  const appKeys = React.useMemo(() => {
    const keys: string[] = [];
    for (const screen of screens) {
      if (screen.app_key && !keys.includes(screen.app_key)) keys.push(screen.app_key);
    }
    return keys;
  }, [screens]);

  const filteredScreens = React.useMemo(
    () => filterScreens(screens, query, appFilter),
    [screens, query, appFilter],
  );

  const linkedCounts = React.useMemo(() => {
    const counts = new Map<string, number>();
    for (const node of Array.isArray(workspace.spec_nodes) ? workspace.spec_nodes : []) {
      if (!node || typeof node !== "object" || !node.screen_id) continue;
      counts.set(node.screen_id, (counts.get(node.screen_id) ?? 0) + 1);
    }
    return counts;
  }, [workspace.spec_nodes]);

  const preferredDefault =
    screens.find((screen) => !["generic", "public_shell"].includes(screen.layout ?? "")) ?? screens[0];
  const selectedScreen =
    screens.find((screen) => screen.id === selectedId) ??
    filteredScreens.find((screen) => screen.id === selectedId) ??
    preferredDefault ??
    null;

  const apps = Array.isArray(workspace.overview?.apps) ? workspace.overview.apps : [];
  const appName = selectedScreen
    ? apps.find((app) => app && app.key === selectedScreen.app_key)?.name
    : undefined;

  const srcDoc = React.useMemo(() => {
    if (!selectedScreen) return "";
    const html = renderWireframeHtml(selectedScreen, { appName });
    return buildPrototypeSrcDoc(html);
  }, [selectedScreen, appName]);

  const frameBytes = React.useMemo(() => prototypeHtmlBytes(srcDoc), [srcDoc]);
  const frameUrl = React.useMemo(
    () =>
      srcDoc && frameBytes <= PROTOTYPE_PREVIEW_MAX_BYTES
        ? buildPrototypeFrameUrl(srcDoc)
        : null,
    [srcDoc, frameBytes],
  );

  const rowVirtualizer = useVirtualizer<HTMLDivElement, HTMLDivElement>({
    count: filteredScreens.length,
    getScrollElement: () => listRef.current,
    estimateSize: () => LIST_ROW_HEIGHT,
    overscan: 6,
    getItemKey: (index) => filteredScreens[index]?.id ?? index,
    observeElementRect: observeGalleryListRect,
  });

  React.useEffect(() => {
    setCopyStatus("idle");
  }, [srcDoc]);

  const applyFilterChange = (nextQuery: string, nextAppFilter: string) => {
    setQuery(nextQuery);
    setAppFilter(nextAppFilter);
    const nextFiltered = filterScreens(screens, nextQuery, nextAppFilter);
    if (
      nextFiltered.length > 0 &&
      !nextFiltered.some((screen) => screen.id === selectedScreen?.id)
    ) {
      const nextDefault = nextFiltered.find((screen) => !["generic", "public_shell"].includes(screen.layout ?? "")) ?? nextFiltered[0]!;
      setSelectedId(nextDefault.id);
      setCopyStatus("idle");
    }
    if (listRef.current) listRef.current.scrollTop = 0;
  };

  const selectScreen = (screenId: string) => {
    setSelectedId(screenId);
    setCopyStatus("idle");
  };

  const handleCopy = async () => {
    if (!srcDoc) return;
    try {
      if (
        typeof navigator !== "undefined" &&
        navigator.clipboard &&
        typeof navigator.clipboard.writeText === "function"
      ) {
        await navigator.clipboard.writeText(srcDoc);
        setCopyStatus("copied");
        return;
      }
      throw new Error("clipboard unavailable");
    } catch {
      try {
        const textarea = document.createElement("textarea");
        textarea.value = srcDoc;
        textarea.setAttribute("readonly", "");
        textarea.style.position = "fixed";
        textarea.style.top = "-1000px";
        textarea.style.opacity = "0";
        document.body.appendChild(textarea);
        textarea.focus();
        textarea.select();
        const ok =
          typeof document.execCommand === "function" && document.execCommand("copy");
        textarea.remove();
        setCopyStatus(ok ? "copied" : "failed");
      } catch {
        setCopyStatus("failed");
      }
    }
  };

  const handleDownload = () => {
    if (!srcDoc || !selectedScreen) return;
    const blob = new Blob([srcDoc], { type: "text/html;charset=utf-8" });
    const canCreateUrl =
      typeof URL !== "undefined" && typeof URL.createObjectURL === "function";
    const url = canCreateUrl
      ? URL.createObjectURL(blob)
      : `data:text/html;charset=utf-8,${encodeURIComponent(srcDoc)}`;
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = fileNameForScreen(selectedScreen);
    anchor.rel = "noopener";
    anchor.style.display = "none";
    document.body.appendChild(anchor);
    try {
      anchor.click();
    } finally {
      anchor.remove();
      if (canCreateUrl && typeof URL.revokeObjectURL === "function") {
        URL.revokeObjectURL(url);
      }
    }
  };

  if (screens.length === 0 || !selectedScreen) {
    return (
      <div className="space-y-3" data-brief-gallery="true">
        <div>
          <h2 className="text-sm font-semibold text-primary">
            {t("brief.env.prototype.gallery")}
          </h2>
          <p className="text-[11px] text-muted">{t("brief.env.prototype.galleryHint")}</p>
        </div>
        <Panel bordered data-brief-gallery-empty="true">
          <PanelBody className="p-4 text-xs text-secondary">
            {t("brief.env.prototype.galleryEmpty")}
          </PanelBody>
        </Panel>
      </div>
    );
  }

  const linkedNodes: BriefSpecNode[] = (
    Array.isArray(workspace.spec_nodes) ? workspace.spec_nodes : []
  ).filter((node) => node && typeof node === "object" && node.screen_id === selectedScreen.id);
  const sourceRefs = Array.isArray(selectedScreen.source_refs)
    ? selectedScreen.source_refs.filter(
        (ref) => Boolean(ref && typeof ref === "object" && typeof ref.label === "string"),
      )
    : [];
  const imageRefs = Array.isArray(selectedScreen.image_refs)
    ? selectedScreen.image_refs.filter((ref): ref is string => typeof ref === "string")
    : [];

  const renderFrame = (mode: "inline" | "fullscreen", frameKey: string) =>
    frameUrl ? (
      <iframe
        key={frameKey}
        title={`${t("brief.env.prototype.frameTitle")}: ${selectedScreen.title}`}
        data-brief-gallery-frame={mode}
        data-brief-gallery-frame-screen={selectedScreen.id}
        sandbox="allow-scripts"
        src={frameUrl}
        className="h-full w-full border-0 bg-canvas"
      />
    ) : (
      <div
        data-brief-gallery-too-large="true"
        className="flex h-full w-full items-center justify-center bg-canvas p-4 text-center text-xs text-secondary"
      >
        {t("brief.env.prototype.tooLarge")}
      </div>
    );

  return (
    <div className="space-y-3" data-brief-gallery="true">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0">
          <h2 className="text-sm font-semibold text-primary">
            {t("brief.env.prototype.gallery")}
          </h2>
          <p className="text-[11px] text-muted">{t("brief.env.prototype.galleryHint")}</p>
        </div>
        <Badge variant="outline" data-brief-gallery-count="true">
          {t("brief.env.prototype.screensCount", { count: screens.length })}
        </Badge>
      </div>

      <div className="grid gap-3 lg:grid-cols-[300px_minmax(0,1fr)] xl:grid-cols-[330px_minmax(0,1fr)]">
        <Panel bordered data-brief-gallery-sidebar="true">
          <PanelHeader
            title={t("brief.env.prototype.screens")}
            actions={
              <Badge variant="outline" data-brief-gallery-filtered-count="true">
                {filteredScreens.length}
              </Badge>
            }
          />
          <PanelBody className="space-y-2 p-2">
            <Input
              inputSize="sm"
              type="search"
              value={query}
              placeholder={t("brief.env.prototype.searchPlaceholder")}
              aria-label={t("brief.env.prototype.searchPlaceholder")}
              data-brief-gallery-search="true"
              onChange={(event) => applyFilterChange(event.target.value, appFilter)}
            />
            <Select
              selectSize="sm"
              value={appFilter}
              aria-label={t("brief.env.prototype.allApps")}
              data-brief-gallery-app-filter="true"
              onChange={(event) => applyFilterChange(query, event.target.value)}
            >
              <option value="">{t("brief.env.prototype.allApps")}</option>
              {appKeys.map((key) => (
                <option key={key} value={key}>
                  {key}
                </option>
              ))}
            </Select>
            <div
              ref={listRef}
              data-brief-gallery-list="true"
              className="h-[520px] overflow-y-auto rounded-sm border border-subtle bg-panel-raised"
            >
              {filteredScreens.length === 0 ? (
                <div
                  data-brief-gallery-no-results="true"
                  className="p-3 text-center text-[11px] text-secondary"
                >
                  {t("brief.env.gallery.noResults")}
                </div>
              ) : (
                <div
                  style={{
                    height: `${rowVirtualizer.getTotalSize()}px`,
                    position: "relative",
                    width: "100%",
                  }}
                >
                  {rowVirtualizer.getVirtualItems().map((virtualRow) => {
                    const screen = filteredScreens[virtualRow.index];
                    if (!screen) return null;
                    const linkedCount = linkedCounts.get(screen.id) ?? 0;
                    const isSelected = selectedScreen.id === screen.id;
                    return (
                      <div
                        key={virtualRow.key}
                        style={{
                          position: "absolute",
                          top: 0,
                          left: 0,
                          width: "100%",
                          height: `${virtualRow.size}px`,
                          transform: `translateY(${virtualRow.start}px)`,
                        }}
                      >
                        <button
                          type="button"
                          data-brief-gallery-screen={screen.id}
                          data-screen-selected={isSelected ? "true" : "false"}
                          aria-pressed={isSelected}
                          title={screen.title}
                          onClick={() => selectScreen(screen.id)}
                          className={cn(
                            "flex h-full w-full flex-col justify-center gap-0.5 border-b border-subtle px-2 py-1.5 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                            isSelected ? "bg-selected text-primary" : "hover:bg-hover",
                          )}
                        >
                          <span className="flex min-w-0 items-center gap-1.5">
                            <span className="truncate text-xs font-medium text-primary">
                              {screen.title || screen.id}
                            </span>
                            <Badge
                              variant="outline"
                              className="px-1 py-0 text-[9px]"
                              data-brief-gallery-row-app={screen.app_key}
                            >
                              {screen.app_key}
                            </Badge>
                          </span>
                          <span className="flex min-w-0 items-center gap-1.5 text-[10px] text-muted">
                            <code className="truncate font-mono" data-brief-gallery-row-route="true">
                              {screen.route}
                            </code>
                            <span className="shrink-0" data-brief-gallery-row-layout="true">
                              {screen.layout}
                            </span>
                            <span
                              className="shrink-0"
                              data-brief-gallery-row-nodes={linkedCount}
                            >
                              {t("brief.env.gallery.linkedCount", { count: linkedCount })}
                            </span>
                          </span>
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </PanelBody>
        </Panel>

        <div className="min-w-0 space-y-3">
          <Panel bordered data-brief-gallery-preview-panel="true">
            <PanelHeader
              title={t("brief.env.prototype.preview")}
              actions={
                <Badge variant="outline" data-brief-gallery-preview-viewport={viewport}>
                  {viewport === "mobile"
                    ? t("brief.env.prototype.mobile")
                    : t("brief.env.prototype.desktop")}
                </Badge>
              }
            />
            <PanelBody className="space-y-2 p-2">
              <div className="flex flex-wrap items-center gap-1.5">
                <div className="min-w-0 flex-1">
                  <div
                    className="truncate text-xs font-semibold text-primary"
                    data-brief-gallery-title="true"
                    title={selectedScreen.title}
                  >
                    {selectedScreen.title || selectedScreen.id}
                  </div>
                  <div className="mt-0.5 flex flex-wrap items-center gap-1.5">
                    <Badge variant="outline" data-brief-gallery-app={selectedScreen.app_key}>
                      {selectedScreen.app_key}
                    </Badge>
                    <code
                      className="truncate font-mono text-[10px] text-muted"
                      data-brief-gallery-route="true"
                      title={selectedScreen.route}
                    >
                      {selectedScreen.route}
                    </code>
                    <Badge
                      variant="outline"
                      data-brief-gallery-layout={selectedScreen.layout}
                    >
                      {selectedScreen.layout}
                    </Badge>
                  </div>
                </div>
              </div>

              <div
                role="toolbar"
                aria-label={t("brief.env.prototype.preview")}
                className="flex flex-wrap items-center gap-1.5"
              >
                <div
                  role="group"
                  aria-label={t("brief.env.prototype.viewport")}
                  className="inline-flex rounded-sm border border-default bg-panel-raised p-0.5"
                >
                  <button
                    type="button"
                    aria-pressed={viewport === "desktop"}
                    data-brief-gallery-viewport-toggle="desktop"
                    className={cn(
                      "inline-flex items-center gap-1 rounded-sm px-2 py-1 text-[11px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                      viewport === "desktop"
                        ? "bg-selected text-primary"
                        : "text-secondary hover:bg-hover",
                    )}
                    onClick={() => setViewport("desktop")}
                  >
                    <Monitor className="size-3" aria-hidden="true" />
                    {t("brief.env.prototype.desktop")}
                  </button>
                  <button
                    type="button"
                    aria-pressed={viewport === "mobile"}
                    data-brief-gallery-viewport-toggle="mobile"
                    className={cn(
                      "inline-flex items-center gap-1 rounded-sm px-2 py-1 text-[11px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                      viewport === "mobile"
                        ? "bg-selected text-primary"
                        : "text-secondary hover:bg-hover",
                    )}
                    onClick={() => setViewport("mobile")}
                  >
                    <Smartphone className="size-3" aria-hidden="true" />
                    {t("brief.env.prototype.mobile")}
                  </button>
                </div>
                <Button
                  size="xs"
                  variant="secondary"
                  onClick={() => setReloadKey((value) => value + 1)}
                  data-brief-gallery-reload="true"
                >
                  <RefreshCw className="size-3" aria-hidden="true" />
                  {t("brief.env.prototype.reload")}
                </Button>
                <Button
                  size="xs"
                  variant="secondary"
                  title={t("brief.env.prototype.openFullscreen")}
                  onClick={() => setFullscreenOpen(true)}
                  data-brief-gallery-fullscreen-open="true"
                >
                  <Maximize2 className="size-3" aria-hidden="true" />
                  {t("brief.env.prototype.fullscreen")}
                </Button>
                <Button
                  size="xs"
                  variant="secondary"
                  onClick={() => void handleCopy()}
                  data-brief-gallery-copy="true"
                >
                  <Copy className="size-3" aria-hidden="true" />
                  {t("brief.env.prototype.copyHtml")}
                </Button>
                <Button
                  size="xs"
                  variant="secondary"
                  onClick={handleDownload}
                  data-brief-gallery-download="true"
                >
                  <Download className="size-3" aria-hidden="true" />
                  {t("brief.env.prototype.downloadHtml")}
                </Button>
                <Button
                  size="xs"
                  variant={showCode ? "primary" : "secondary"}
                  aria-expanded={showCode}
                  onClick={() => setShowCode((value) => !value)}
                  data-brief-gallery-code-toggle="true"
                >
                  <Code2 className="size-3" aria-hidden="true" />
                  {showCode
                    ? t("brief.env.prototype.hideCode")
                    : t("brief.env.prototype.viewCode")}
                </Button>
              </div>

              <div
                data-brief-gallery-viewport={viewport}
                className={cn(
                  "mx-auto h-[520px] overflow-hidden rounded-sm border border-subtle bg-canvas",
                  viewport === "mobile" ? "w-[375px] max-w-full" : "w-full",
                )}
              >
                {renderFrame("inline", `inline-${selectedScreen.id}-${reloadKey}`)}
              </div>

              <div
                role="status"
                aria-live="polite"
                data-brief-gallery-copy-status={copyStatus}
                className={cn(
                  "min-h-4 text-[11px]",
                  copyStatus === "failed" ? "text-danger" : "text-success",
                )}
              >
                {copyStatus === "copied"
                  ? t("brief.env.prototype.copied")
                  : copyStatus === "failed"
                    ? t("brief.env.gallery.copyFailed")
                    : ""}
              </div>
            </PanelBody>
          </Panel>

          {showCode ? (
            <Panel bordered data-brief-gallery-code-panel="true">
              <PanelHeader
                title={t("brief.env.prototype.htmlLabel")}
                actions={
                  <Badge variant="outline" data-brief-gallery-code-bytes={frameBytes}>
                    {frameBytes} B
                  </Badge>
                }
              />
              <PanelBody className="p-2">
                <pre
                  data-brief-gallery-code="true"
                  className="max-h-72 overflow-auto whitespace-pre-wrap break-all rounded-sm border border-subtle bg-panel-raised p-2 font-mono text-[10px] leading-relaxed text-secondary"
                >
                  {srcDoc}
                </pre>
              </PanelBody>
            </Panel>
          ) : null}

          <Panel bordered data-brief-gallery-meta="true">
            <PanelHeader
              title={t("brief.env.prototype.screenMeta")}
              actions={<Badge variant="outline">{selectedScreen.id}</Badge>}
            />
            <PanelBody className="space-y-3 p-3 text-xs">
              <dl className="grid gap-2 sm:grid-cols-2">
                <div data-brief-gallery-meta-summary="true">
                  <dt className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                    {t("brief.env.field.summary")}
                  </dt>
                  <dd className="mt-0.5 text-secondary">{selectedScreen.summary || "—"}</dd>
                </div>
                <div data-brief-gallery-meta-layout="true">
                  <dt className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                    {t("brief.env.field.layout")}
                  </dt>
                  <dd className="mt-0.5">
                    <Badge variant="outline" data-brief-gallery-meta-layout-badge="true">
                      {selectedScreen.layout}
                    </Badge>
                  </dd>
                </div>
                <div data-brief-gallery-meta-route="true">
                  <dt className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                    {t("brief.env.field.route")}
                  </dt>
                  <dd className="mt-0.5 font-mono text-[11px] text-secondary">
                    {selectedScreen.route}
                  </dd>
                </div>
                <div data-brief-gallery-meta-states="true">
                  <dt className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                    {t("brief.env.field.states")}
                  </dt>
                  <dd className="mt-0.5 flex flex-wrap gap-1">
                    {(selectedScreen.states ?? []).length > 0 ? (
                      (selectedScreen.states ?? []).map((state, index) => (
                        <Badge key={`${state}-${index}`} variant="info">
                          {state}
                        </Badge>
                      ))
                    ) : (
                      <span className="text-muted">—</span>
                    )}
                  </dd>
                </div>
                <div data-brief-gallery-meta-actions="true" className="sm:col-span-2">
                  <dt className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                    {t("brief.env.field.actions")}
                  </dt>
                  <dd className="mt-0.5 flex flex-wrap gap-1">
                    {(selectedScreen.actions ?? []).length > 0 ? (
                      (selectedScreen.actions ?? []).map((action, index) => (
                        <Badge key={`${action}-${index}`} variant="outline">
                          {action}
                        </Badge>
                      ))
                    ) : (
                      <span className="text-muted">—</span>
                    )}
                  </dd>
                </div>
              </dl>

              {selectedScreen.notes ? (
                <div data-brief-gallery-meta-notes="true">
                  <h3 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                    {t("brief.env.prototype.notes")}
                  </h3>
                  <p className="mt-0.5 whitespace-pre-wrap leading-relaxed text-secondary">
                    {selectedScreen.notes}
                  </p>
                </div>
              ) : null}

              <div data-brief-gallery-linked-nodes="true">
                <div className="flex items-center gap-1.5">
                  <h3 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                    {t("brief.env.prototype.linkedNodes")}
                  </h3>
                  <Badge variant="outline">{linkedNodes.length}</Badge>
                </div>
                {linkedNodes.length === 0 ? (
                  <p className="mt-1 text-[11px] text-muted">
                    {t("brief.env.overview.emptyList")}
                  </p>
                ) : (
                  <ul className="mt-1 space-y-1">
                    {linkedNodes.map((node) => (
                      <li
                        key={node.id}
                        data-brief-gallery-linked-node={node.id}
                        className="flex flex-wrap items-center gap-1.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-[11px]"
                      >
                        <Badge variant="outline" className="px-1 py-0 text-[9px]">
                          {node.kind}
                        </Badge>
                        <span className="font-medium text-primary">
                          {node.title || node.id}
                        </span>
                        {node.route ? (
                          <code className="font-mono text-[10px] text-muted">{node.route}</code>
                        ) : null}
                      </li>
                    ))}
                  </ul>
                )}
              </div>

              <div data-brief-gallery-sources="true">
                <h3 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                  {t("brief.env.prototype.sourceRefs")}
                </h3>
                {sourceRefs.length === 0 ? (
                  <p className="mt-1 text-[11px] text-muted">
                    {t("brief.env.overview.emptyList")}
                  </p>
                ) : (
                  <ul className="mt-1 space-y-1">
                    {sourceRefs.map((ref, index) => {
                      const href = safeHttpUrl(ref.url);
                      return (
                        <li
                          key={`${ref.kind}-${ref.label}-${index}`}
                          data-brief-gallery-source={index}
                          className="flex flex-wrap items-center gap-1.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-[11px]"
                        >
                          <Badge variant="outline" className="px-1 py-0 text-[9px]">
                            {ref.kind}
                          </Badge>
                          {href ? (
                            <a
                              href={href}
                              target="_blank"
                              rel="noopener noreferrer"
                              data-brief-gallery-source-link="true"
                              className="inline-flex items-center gap-1 text-link underline-offset-2 hover:underline"
                            >
                              <ExternalLink className="size-2.5" aria-hidden="true" />
                              {ref.label || ref.url || ref.path || href}
                            </a>
                          ) : (
                            <span className="text-secondary">{ref.label || ref.kind}</span>
                          )}
                          {ref.url && !href ? (
                            <span className="font-mono text-[10px] text-muted">{ref.url}</span>
                          ) : null}
                          {ref.path ? (
                            <span className="font-mono text-[10px] text-muted">{ref.path}</span>
                          ) : null}
                          {ref.note ? (
                            <span className="text-[10px] text-muted">{ref.note}</span>
                          ) : null}
                        </li>
                      );
                    })}
                  </ul>
                )}
              </div>

              {imageRefs.length > 0 ? (
                <div data-brief-gallery-images="true">
                  <h3 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                    {t("brief.env.prototype.imagesCount", { count: imageRefs.length })}
                  </h3>
                  <ul className="mt-1 space-y-1">
                    {imageRefs.map((ref, index) => {
                      const separator = ref.indexOf(" | ");
                      const label = separator >= 0 ? ref.slice(0, separator) : ref;
                      const rawUrl = separator >= 0 ? ref.slice(separator + 3) : ref;
                      const href = safeHttpUrl(rawUrl);
                      return (
                        <li
                          key={`${ref}-${index}`}
                          data-brief-gallery-image-ref={index}
                          title={ref}
                          className="truncate font-mono text-[10px] text-secondary"
                        >
                          {href ? (
                            <a
                              href={href}
                              target="_blank"
                              rel="noopener noreferrer"
                              data-brief-gallery-image-link="true"
                              className="inline-flex max-w-full items-center gap-1 text-link underline-offset-2 hover:underline"
                            >
                              <ExternalLink className="size-2.5 shrink-0" aria-hidden="true" />
                              <span className="truncate">
                                {label}
                                {label !== href ? ` · ${href}` : ""}
                              </span>
                            </a>
                          ) : (
                            ref
                          )}
                        </li>
                      );
                    })}
                  </ul>
                </div>
              ) : null}
            </PanelBody>
          </Panel>
        </div>
      </div>

      <Dialog open={fullscreenOpen} onOpenChange={setFullscreenOpen}>
        <DialogContent
          data-brief-gallery-fullscreen="true"
          className="max-w-5xl"
          closeLabel={t("brief.env.prototype.closeFullscreen")}
          showCloseButton={false}
        >
          <DialogHeader>
            <DialogTitle>{selectedScreen.title || selectedScreen.id}</DialogTitle>
            <DialogDescription>
              {t("brief.env.prototype.sandboxNote")}
            </DialogDescription>
          </DialogHeader>
          <div
            data-brief-gallery-fullscreen-viewport={viewport}
            className={cn(
              "mx-auto h-[70vh] overflow-hidden rounded-sm border border-subtle bg-canvas",
              viewport === "mobile" ? "w-[375px] max-w-full" : "w-full",
            )}
          >
            {renderFrame("fullscreen", `fullscreen-${selectedScreen.id}-${reloadKey}`)}
          </div>
          <DialogFooter>
            <Button
              variant="secondary"
              size="sm"
              title={t("brief.env.prototype.closeFullscreen")}
              data-brief-gallery-fullscreen-close="true"
              onClick={() => setFullscreenOpen(false)}
            >
              {t("brief.env.wizard.close")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}

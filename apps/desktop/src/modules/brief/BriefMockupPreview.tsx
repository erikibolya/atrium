import * as React from "react";
import { ExternalLink, RefreshCw } from "lucide-react";
import { Badge, Button, cn } from "@atrium/ui";

import type { BriefScreenSpec, BriefSpecNode } from "./types";
import type { WorkspaceTranslate } from "./workspace";
import {
  buildPrototypeFrameUrl,
  buildPrototypeSrcDoc,
  PROTOTYPE_PREVIEW_MAX_BYTES,
  prototypeHtmlBytes,
  safeHttpUrl,
} from "./workspace";
import { renderWireframeHtml } from "./wireframe";

export interface BriefMockupPreviewProps {
  screen: BriefScreenSpec | null;
  node?: BriefSpecNode | null;
  appName?: string;
  t: WorkspaceTranslate;
  className?: string;
  frameClassName?: string;
  headerActions?: React.ReactNode;
}

export function mockupSrcFor(
  screen: BriefScreenSpec,
  node?: BriefSpecNode | null,
  appName?: string,
): string {
  const html = renderWireframeHtml(screen, {
    appName,
    highlightElementId: node?.element_id,
    highlightLabel: node?.kind === "action" || node?.kind === "rule" || node?.kind === "state" ? node.title : undefined,
  });
  return buildPrototypeSrcDoc(html);
}

export function mockupFrameUrlFor(srcDoc: string): string | null {
  if (prototypeHtmlBytes(srcDoc) > PROTOTYPE_PREVIEW_MAX_BYTES) return null;
  return buildPrototypeFrameUrl(srcDoc);
}

/** Single sandboxed preview of the generated static HTML wireframe linked to a spec node. */
export function BriefMockupPreview({
  screen,
  node,
  appName,
  t,
  className,
  frameClassName,
  headerActions,
}: BriefMockupPreviewProps) {
  const [reloadKey, setReloadKey] = React.useState(0);

  // Key regeneration by screen content, not object identity: workspace edits clone the whole
  // workspace, so node-only edits must not rebuild/reload the iframe.
  const screenSignature = React.useMemo(() => (screen ? JSON.stringify(screen) : ""), [screen]);
  const srcDoc = React.useMemo(
    () => (screen ? mockupSrcFor(screen, node, appName) : ""),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [screenSignature, node?.id, node?.element_id, node?.title, appName],
  );
  const frameUrl = React.useMemo(() => (srcDoc ? mockupFrameUrlFor(srcDoc) : null), [srcDoc]);

  if (!screen) {
    return (
      <div
        data-brief-mockup="empty"
        className={cn("rounded-sm border border-dashed border-subtle bg-panel-raised p-3 text-xs text-secondary", className)}
      >
        {t("brief.env.mockup.empty")}
      </div>
    );
  }

  return (
    <div
      data-brief-mockup="true"
      data-brief-mockup-screen={screen.id}
      data-brief-mockup-node={node?.id ?? ""}
      className={cn("flex min-h-0 flex-col rounded-sm border border-subtle bg-panel", className)}
    >
      <div className="flex shrink-0 flex-wrap items-center gap-1.5 border-b border-subtle bg-toolbar px-2 py-1.5">
        <div className="min-w-0 flex-1">
          <div className="truncate text-[11px] font-semibold text-primary" title={screen.title}>
            {screen.title}
          </div>
          <div className="truncate font-mono text-[10px] text-muted" title={screen.route}>
            {t("brief.env.mockup.route")}: {screen.route}
          </div>
        </div>
        <Badge variant="outline">{screen.app_key}</Badge>
        {headerActions}
        <Button
          size="xs"
          variant="ghost"
          onClick={() => setReloadKey((value) => value + 1)}
          aria-label={t("brief.env.mockup.reload")}
          data-brief-mockup-reload="true"
        >
          <RefreshCw className="size-3" aria-hidden="true" />
        </Button>
      </div>
      {node && (node.kind === "action" || node.kind === "rule" || node.kind === "state") ? (
        <div className="border-b border-subtle bg-warning-bg px-2 py-1 text-[10px] text-warning" data-brief-mockup-highlight={node.id}>
          {t("brief.env.mockup.highlight", { label: node.title })}
        </div>
      ) : null}
      <div className={cn("min-h-0 flex-1 overflow-hidden bg-canvas", frameClassName ?? "h-[280px]")}>
        {frameUrl ? (
          <iframe
            key={`${screen.id}-${reloadKey}`}
            title={`${t("brief.env.mockup.title")}: ${screen.title}`}
            data-brief-mockup-frame="true"
            sandbox="allow-scripts"
            src={frameUrl}
            className="h-full w-full border-0 bg-canvas"
          />
        ) : (
          <div
            data-brief-mockup-too-large="true"
            className="flex h-full items-center justify-center p-3 text-center text-[11px] text-secondary"
          >
            {t("brief.env.prototype.tooLarge")}
          </div>
        )}
      </div>
      {Array.isArray(screen.source_refs) && screen.source_refs.length > 0 ? (
        <div className="flex shrink-0 flex-wrap gap-1 border-t border-subtle bg-panel-raised px-2 py-1">
          {screen.source_refs.slice(0, 4).map((ref, index) => {
            const href = safeHttpUrl(ref.url);
            return href ? (
              <a
                key={`${ref.label}-${index}`}
                href={href}
                target="_blank"
                rel="noopener noreferrer"
                data-brief-mockup-source-link="true"
                title={ref.label}
                className="inline-flex items-center rounded-sm border border-subtle bg-panel px-1.5 py-0.5 text-[10px] text-link underline-offset-2 hover:underline"
              >
                <ExternalLink className="mr-1 size-2.5" aria-hidden="true" />
                {ref.kind}
                {ref.kind === "repository" ? `: ${ref.label.replace(/^(Razor|Scaffold)\s*/i, "").split("/").pop()}` : ""}
              </a>
            ) : (
              <Badge key={`${ref.label}-${index}`} variant="outline" title={ref.path ?? ref.label}>
                {ref.kind}
                {ref.path ? `: ${ref.path.split("/").pop()}` : ""}
              </Badge>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}

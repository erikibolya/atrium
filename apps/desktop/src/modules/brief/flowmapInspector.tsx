import * as React from "react";
import { ExternalLink as ExternalLinkIcon, GitBranch, Map as MapIcon } from "lucide-react";
import { Badge, Button, cn } from "@atrium/ui";

import { BriefMockupPreview } from "./BriefMockupPreview";
import { flowMapKindMeta, flowMapKindLabel } from "./flowmapGraph";
import {
  ancestorsOf,
  childrenOf,
  relatedNodesFor,
  resolveNodeScreen,
  type BriefSpecIndex,
} from "./spec";
import type { BriefSpecNode, BriefWorkspaceSourceRef, BriefWorkspaceView } from "./types";
import {
  safeHttpUrl,
  workspaceStateLabel,
  workspaceStateTone,
  type WorkspaceTranslate,
} from "./workspace";

export interface FlowMapInspectorProps {
  workspace: BriefWorkspaceView;
  index: BriefSpecIndex;
  t: WorkspaceTranslate;
  node: BriefSpecNode | null;
  isExternal: boolean;
  appNameFor: (appKey?: string) => string;
  onOpenNode: (nodeId: string) => void;
  onDrillNode: (nodeId: string) => void;
}

function SourceRefItem({
  sourceRef,
  t,
}: {
  sourceRef: BriefWorkspaceSourceRef;
  t: WorkspaceTranslate;
}) {
  const href = safeHttpUrl(sourceRef.url);
  return (
    <li
      data-map-source="true"
      data-map-source-kind={sourceRef.kind}
      className="rounded-sm border border-subtle bg-panel-raised px-2 py-1.5"
    >
      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
        <Badge variant="outline">{sourceRef.kind || t("brief.env.map.source")}</Badge>
        <span className="min-w-0 truncate text-[11px] font-medium text-primary" title={sourceRef.label}>
          {sourceRef.label}
        </span>
      </div>
      {href ? (
        <a
          href={href}
          target="_blank"
          rel="noopener noreferrer"
          data-map-source-link="true"
          className="mt-1 inline-flex max-w-full items-center gap-1 break-all text-[10px] text-link underline-offset-2 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
        >
          <ExternalLinkIcon className="size-2.5 shrink-0" aria-hidden="true" />
          {sourceRef.url}
        </a>
      ) : sourceRef.url ? (
        <div data-map-source-unsafe="true" className="mt-1 break-all font-mono text-[10px] text-muted">
          {sourceRef.url}
        </div>
      ) : null}
      {sourceRef.path ? (
        <div className="mt-1 break-all font-mono text-[10px] text-secondary" data-map-source-path="true">
          {sourceRef.path}
        </div>
      ) : null}
      {sourceRef.note ? (
        <p className="mt-1 text-[10px] leading-snug text-muted">{sourceRef.note}</p>
      ) : null}
    </li>
  );
}

function RelatedList({
  direction,
  items,
  t,
  onOpenNode,
}: {
  direction: "outgoing" | "incoming";
  items: Array<{ edge: { id: string; label?: string; kind?: string }; node: BriefSpecNode }>;
  t: WorkspaceTranslate;
  onOpenNode: (nodeId: string) => void;
}) {
  return (
    <div data-map-related={direction}>
      <h4 className="mb-1 text-[10px] font-semibold uppercase tracking-wide text-muted">
        {direction === "outgoing" ? t("brief.env.map.outgoing") : t("brief.env.map.incoming")}
      </h4>
      {items.length === 0 ? (
        <p className="text-[11px] text-muted">{t("brief.env.overview.emptyList")}</p>
      ) : (
        <ul className="space-y-1">
          {items.map(({ edge, node }) => {
            const edgeKind = edge.kind ?? "related";
            const label = (edge.label ?? "").trim() || flowMapKindLabel(edgeKind);
            return (
              <li key={`${direction}-${edge.id}`}>
                <button
                  type="button"
                  data-map-edge-link={direction}
                  data-map-edge-id={edge.id}
                  data-map-edge-target={node.id}
                  onClick={() => onOpenNode(node.id)}
                  className="flex w-full min-w-0 items-center gap-1.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-left hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                >
                  <GitBranch className="size-3 shrink-0 text-muted" aria-hidden="true" />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[11px] font-medium text-primary">
                      {node.title}
                    </span>
                    <span className="block truncate text-[10px] text-secondary">
                      {flowMapKindLabel(edgeKind)} · {label}
                    </span>
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

export function FlowMapInspector({
  workspace,
  index,
  t,
  node,
  isExternal,
  appNameFor,
  onOpenNode,
  onDrillNode,
}: FlowMapInspectorProps) {
  const screen = node ? resolveNodeScreen(index, node) : null;
  const overview = workspace.overview && typeof workspace.overview === "object" ? workspace.overview : {};
  const apps = Array.isArray(overview.apps) ? overview.apps : [];

  if (!node) {
    return (
      <div
        data-map-inspector="true"
        data-map-inspector-node=""
        className="flex min-h-48 flex-col gap-2 rounded-md border border-subtle bg-panel p-3"
      >
        <h3 className="text-xs font-semibold text-primary">{t("brief.env.map.selected")}</h3>
        <p data-map-inspector-empty="true" className="text-[11px] text-secondary">
          {t("brief.env.diagrams.noNode")}
        </p>
      </div>
    );
  }

  const meta = flowMapKindMeta(node.kind);
  const kindLabel = meta.label;
  const appLabel = node.app_key ? appNameFor(node.app_key) || node.app_key : "";
  const statusLabel = node.status ? workspaceStateLabel(t, node.status) : "";
  const statusTone = workspaceStateTone(node.status);
  const routeLabel = node.route ?? (!isExternal ? screen?.route : undefined) ?? "";
  const parent = node.parent_id ? index.byId.get(node.parent_id) ?? null : null;
  const children = childrenOf(index, node.id);
  const childCap = 24;
  const shownChildren = children.slice(0, childCap);
  const hiddenChildCount = children.length - shownChildren.length;
  const related = relatedNodesFor(index, node.id);
  const sourceRefs = Array.isArray(node.source_refs)
    ? node.source_refs.filter((ref) => Boolean(ref && typeof ref === "object"))
    : [];
  const tags = Array.isArray(node.tags) ? node.tags.filter((tag) => typeof tag === "string") : [];
  const appOptions = apps.filter((app) => app.key === node.app_key || app.key === screen?.app_key);
  const appDisplay = appLabel || appOptions[0]?.name || "";
  const screenAppName = screen ? appNameFor(screen.app_key) : "";
  const ancestors = ancestorsOf(index, node.id);
  const pathLabel = ancestors.map((ancestor) => ancestor.title).join(" / ");
  const externalNode = isExternal || node.kind === "external";

  return (
    <div
      data-map-inspector="true"
      data-map-inspector-node={node.id}
      data-map-inspector-external={externalNode ? "true" : "false"}
      className="flex min-h-0 flex-col gap-3 rounded-md border border-subtle bg-panel p-3 lg:max-h-[680px] lg:overflow-y-auto"
    >
      <div className="flex min-w-0 flex-col gap-1.5">
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="text-[10px] font-semibold uppercase tracking-wide text-muted">
            {t("brief.env.map.selected")}
          </span>
          <Badge variant="outline" className={meta.badgeClass} data-map-inspector-kind={node.kind}>
            {kindLabel}
          </Badge>
          {externalNode ? (
            <Badge variant="outline" className="border-dashed border-strong">
              {t("brief.env.map.external")}
            </Badge>
          ) : null}
        </div>
        <h3 data-map-inspector-title="true" className="break-words text-sm font-semibold text-primary">
          {node.title}
        </h3>
        {pathLabel ? (
          <p data-map-inspector-path="true" className="break-words text-[10px] text-muted">
            {pathLabel}
          </p>
        ) : null}
        <div className="flex flex-wrap items-center gap-1.5">
          <Button
            size="xs"
            variant="secondary"
            data-map-drill-selected="true"
            onClick={() => onDrillNode(node.id)}
          >
            {t("brief.env.map.drillDown")}
          </Button>
          <Button
            size="xs"
            variant="ghost"
            data-map-show-in-map="true"
            onClick={() => onOpenNode(node.id)}
          >
            <MapIcon className="size-3" aria-hidden="true" />
            {t("brief.env.map.openMap")}
          </Button>
        </div>
      </div>

      <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1 text-[11px]">
        <dt className="text-muted">{t("brief.env.map.kind")}</dt>
        <dd className="min-w-0 break-words text-primary" data-map-meta="kind">
          {kindLabel}
        </dd>
        <dt className="text-muted">{t("brief.env.map.app")}</dt>
        <dd className="min-w-0 break-words text-primary" data-map-meta="app">
          {appDisplay || "—"}
        </dd>
        <dt className="text-muted">{t("brief.env.map.status")}</dt>
        <dd className="min-w-0 break-words" data-map-meta="status">
          {statusLabel ? (
            <Badge variant={statusTone}>{statusLabel}</Badge>
          ) : (
            <span className="text-primary">—</span>
          )}
        </dd>
        <dt className="text-muted">{t("brief.env.map.route")}</dt>
        <dd className="min-w-0 break-words font-mono text-[10px] text-primary" data-map-meta="route">
          {routeLabel || "—"}
        </dd>
        {node.actor ? (
          <>
            <dt className="text-muted">{t("brief.env.field.actor")}</dt>
            <dd className="min-w-0 break-words text-primary">{node.actor}</dd>
          </>
        ) : null}
        {node.trigger ? (
          <>
            <dt className="text-muted">{t("brief.env.field.trigger")}</dt>
            <dd className="min-w-0 break-words text-primary">{node.trigger}</dd>
          </>
        ) : null}
        {node.outcome ? (
          <>
            <dt className="text-muted">{t("brief.env.field.outcome")}</dt>
            <dd className="min-w-0 break-words text-primary">{node.outcome}</dd>
          </>
        ) : null}
        {tags.length > 0 ? (
          <>
            <dt className="text-muted">{t("brief.env.field.tags")}</dt>
            <dd className="flex min-w-0 flex-wrap gap-1">
              {tags.map((tag) => (
                <Badge key={tag} variant="outline">
                  {tag}
                </Badge>
              ))}
            </dd>
          </>
        ) : null}
      </dl>

      {node.summary ? (
        <p data-map-summary="true" className="text-xs leading-relaxed text-secondary">
          {node.summary}
        </p>
      ) : null}
      {node.detail ? (
        <p
          data-map-detail="true"
          className="whitespace-pre-wrap break-words text-[11px] leading-relaxed text-secondary"
        >
          {node.detail}
        </p>
      ) : null}

      <section aria-label={t("brief.env.map.mockup")} data-map-section="mockup" className="space-y-1.5">
        <h4 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
          {t("brief.env.map.mockup")}
        </h4>
        {externalNode ? (
          <div
            data-map-external-note="true"
            className="rounded-sm border border-dashed border-strong bg-panel-raised p-2 text-[11px] leading-relaxed text-secondary"
          >
            <span className="font-medium text-primary">{t("brief.env.map.external")}</span>
            {" — "}
            {t("brief.env.mockup.empty")}
          </div>
        ) : (
          <div data-map-mockup="true" data-map-mockup-screen={screen?.id ?? ""}>
            <BriefMockupPreview
              screen={screen}
              node={node}
              appName={screenAppName || appDisplay || appOptions[0]?.name}
              t={t}
            />
          </div>
        )}
      </section>

      <section aria-label={t("brief.env.map.source")} className="space-y-1.5" data-map-section="sources">
        <h4 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
          {t("brief.env.map.source")}
        </h4>
        {sourceRefs.length === 0 ? (
          <p data-map-no-sources="true" className="text-[11px] text-muted">
            {t("brief.env.map.noSources")}
          </p>
        ) : (
          <ul className="space-y-1.5">
            {sourceRefs.map((sourceRef, sourceIndex) => (
              <SourceRefItem
                key={`${sourceRef.kind}-${sourceRef.label}-${sourceIndex}`}
                sourceRef={sourceRef}
                t={t}
              />
            ))}
          </ul>
        )}
      </section>

      {parent ? (
        <section aria-label={t("brief.env.map.parent")} data-map-section="parent">
          <h4 className="mb-1 text-[10px] font-semibold uppercase tracking-wide text-muted">
            {t("brief.env.map.parent")}
          </h4>
          <button
            type="button"
            data-map-parent-link={parent.id}
            onClick={() => onOpenNode(parent.id)}
            className="flex w-full min-w-0 items-center gap-1.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-left hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
          >
            <span
              className={cn(
                "inline-flex size-3.5 shrink-0 items-center justify-center rounded-sm border",
                flowMapKindMeta(parent.kind).badgeClass,
              )}
              aria-hidden="true"
            />
            <span className="min-w-0 flex-1 truncate text-[11px] font-medium text-primary">
              {parent.title}
            </span>
            <span className="shrink-0 text-[10px] text-muted">
              {flowMapKindMeta(parent.kind).label}
            </span>
          </button>
        </section>
      ) : null}

      {children.length > 0 ? (
        <section aria-label={t("brief.env.map.children")} data-map-section="children">
          <h4 className="mb-1 flex items-center justify-between gap-2 text-[10px] font-semibold uppercase tracking-wide text-muted">
            <span>{t("brief.env.map.children")}</span>
            <span className="font-normal normal-case">{children.length}</span>
          </h4>
          <ul className="space-y-1">
            {shownChildren.map((child) => (
              <li key={child.id}>
                <button
                  type="button"
                  data-map-child-link={child.id}
                  onClick={() => onOpenNode(child.id)}
                  className="flex w-full min-w-0 items-center gap-1.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-left hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                >
                  <span
                    className={cn(
                      "size-2 shrink-0 rounded-full border",
                      flowMapKindMeta(child.kind).badgeClass,
                    )}
                    aria-hidden="true"
                  />
                  <span className="min-w-0 flex-1 truncate text-[11px] font-medium text-primary">
                    {child.title}
                  </span>
                  <span className="shrink-0 text-[10px] text-muted">
                    {flowMapKindMeta(child.kind).label}
                  </span>
                </button>
              </li>
            ))}
          </ul>
          {hiddenChildCount > 0 ? (
            <p data-map-inspector-hidden-children={hiddenChildCount} className="mt-1 text-[10px] text-muted">
              {t("brief.env.map.hiddenChildren", { count: hiddenChildCount })}
            </p>
          ) : null}
        </section>
      ) : null}

      <section aria-label={t("brief.env.map.edges")} className="space-y-2" data-map-section="edges">
        <RelatedList
          direction="outgoing"
          items={related.outgoing}
          t={t}
          onOpenNode={onOpenNode}
        />
        <RelatedList
          direction="incoming"
          items={related.incoming}
          t={t}
          onOpenNode={onOpenNode}
        />
      </section>

    </div>
  );
}

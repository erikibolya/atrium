import * as React from "react";
import { ArrowUp, ChevronRight, Search } from "lucide-react";
import { Badge, Button, Input, Select, cn } from "@atrium/ui";
import {
  Background,
  Controls,
  MarkerType,
  MiniMap,
  ReactFlow,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";

import {
  FLOWMAP_EDGE_TYPES,
  FLOWMAP_NODE_TYPES,
  flowMapEdgeKindLabel,
  flowMapKindLabel,
  flowMapKindMeta,
  flowMapMiniMapNodeColor,
  type FlowMapEdgeData,
  type FlowMapEdgeType,
  type FlowMapNodeData,
  type FlowMapNodeType,
} from "./flowmapGraph";
import { FlowMapInspector } from "./flowmapInspector";
import { useMapSearch } from "./mapSearch";
import {
  FLOWMAP_FOCUS_MAX_CHILDREN,
  FLOWMAP_FOCUS_MAX_EXTERNAL,
  FLOWMAP_FOCUS_MAX_NODES,
  FLOWMAP_NODE_HEIGHT,
  FLOWMAP_NODE_WIDTH,
  FLOWMAP_SEARCH_LIMIT,
  layoutFlowGraph,
} from "./flowmapLayout";
import {
  ancestorsOf,
  buildFocusGraph,
  buildSpecIndex,
  childrenOf,
  searchSpecNodes,
  specCoverage,
} from "./spec";
import { workspaceStateLabel, type WorkspaceSectionProps } from "./workspace";

const MapInspector = React.memo(FlowMapInspector);

interface FlowMapEdgeModel {
  id: string;
  source: string;
  target: string;
  kind: string;
  label?: string;
  external: boolean;
}

const FLOWMAP_LEGEND_KINDS = [
  "portfolio",
  "app",
  "book",
  "page",
  "screen",
  "action",
  "rule",
  "state",
  "external",
] as const;

export function BriefEnvironmentFlowMap({
  workspace,
  mapIndex,
  t,
  selectedNodeId: sharedSelectedNodeId,
  onSelectNode,
}: WorkspaceSectionProps) {
  const [focusId, setFocusId] = React.useState<string | null>(null);
  const [internalSelectedNodeId, setInternalSelectedNodeId] = React.useState<string | null>(null);
  const selectedNodeId =
    sharedSelectedNodeId !== undefined ? sharedSelectedNodeId : internalSelectedNodeId;
  const setSelectedNodeId = React.useCallback(
    (nextId: string | null) => {
      if (sharedSelectedNodeId === undefined) setInternalSelectedNodeId(nextId);
      onSelectNode?.(nextId);
    },
    [onSelectNode, sharedSelectedNodeId],
  );
  const [query, setQuery] = React.useState("");
  const [resultsHidden, setResultsHidden] = React.useState(false);
  const [appFilter, setAppFilter] = React.useState("");
  const [kindFilter, setKindFilter] = React.useState("");
  const [statusFilter, setStatusFilter] = React.useState("");

  const index = React.useMemo(
    () => mapIndex ?? buildSpecIndex(workspace),
    // Rebuild only when graph inputs change, not on unrelated overview/metadata edits.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [mapIndex, workspace.spec_nodes, workspace.spec_edges, workspace.screens, workspace.overview?.sources],
  );
  const hasNodes = index.nodes.length > 0;

  React.useEffect(() => {
    if (selectedNodeId && !index.byId.has(selectedNodeId)) setSelectedNodeId(null);
    if (focusId && !index.byId.has(focusId)) setFocusId(null);
  }, [index, selectedNodeId, focusId, setSelectedNodeId]);

  const appNames = React.useMemo(() => {
    const map = new Map<string, string>();
    const apps = Array.isArray(workspace.overview?.apps) ? workspace.overview.apps : [];
    for (const app of apps) {
      if (app && app.key) map.set(app.key, app.name || app.key);
    }
    return map;
  }, [workspace]);

  const appNameFor = React.useCallback(
    (appKey?: string) => {
      if (!appKey) return "";
      return appNames.get(appKey) ?? appKey;
    },
    [appNames],
  );

  const coverage = React.useMemo(() => specCoverage(workspace, index), [workspace, index]);
  const coveragePercent =
    coverage.mockupEligible > 0
      ? Math.round((coverage.mockupCovered / coverage.mockupEligible) * 100)
      : 0;

  const focusGraph = React.useMemo(
    () =>
      buildFocusGraph(index, focusId, {
        maxNodes: FLOWMAP_FOCUS_MAX_NODES,
        maxExternal: FLOWMAP_FOCUS_MAX_EXTERNAL,
        maxChildren: FLOWMAP_FOCUS_MAX_CHILDREN,
      }),
    [index, focusId],
  );
  const effectiveFocusId = focusGraph.focusId;

  const handleDrill = React.useCallback(
    (nodeId: string) => {
      const node = index.byId.get(nodeId);
      if (!node) return;
      const children = childrenOf(index, node.id);
      if (children.length > 0) {
        setFocusId(node.id);
      } else {
        const parent =
          node.parent_id && node.parent_id !== node.id
            ? index.byId.get(node.parent_id)
            : undefined;
        setFocusId(parent ? parent.id : node.id);
      }
      setSelectedNodeId(node.id);
    },
    [index, setSelectedNodeId],
  );

  const handleOpenNode = React.useCallback(
    (nodeId: string) => {
      const node = index.byId.get(nodeId);
      if (!node) return;
      const parent =
        node.parent_id && node.parent_id !== node.id
          ? index.byId.get(node.parent_id)
          : undefined;
      let nextFocusId = node.id;
      if (parent) {
        const visibleSiblingIds = childrenOf(index, parent.id)
          .slice(0, FLOWMAP_FOCUS_MAX_CHILDREN)
          .map((child) => child.id);
        nextFocusId = visibleSiblingIds.includes(node.id) ? parent.id : node.id;
      }
      setFocusId(nextFocusId);
      setSelectedNodeId(node.id);
    },
    [index, setSelectedNodeId],
  );

  const handleCanvasKeyDown = React.useCallback(
    (event: React.KeyboardEvent<HTMLDivElement>) => {
      if (event.key !== "Enter") return;
      const target = event.target as HTMLElement | null;
      const nodeElement = target?.closest?.(".react-flow__node") ?? null;
      if (!nodeElement) return;
      const nodeId = nodeElement.getAttribute("data-id");
      if (!nodeId || !index.byId.has(nodeId)) return;
      event.preventDefault();
      event.stopPropagation();
      handleDrill(nodeId);
    },
    [index, handleDrill],
  );

  const focusNode = focusGraph.focus;
  const focusParentId =
    focusNode?.parent_id && focusNode.parent_id !== focusNode.id && index.byId.has(focusNode.parent_id)
      ? focusNode.parent_id
      : null;

  const edgeModels = React.useMemo<FlowMapEdgeModel[]>(() => {
    const visibleIds = new Set(focusGraph.nodes.map((entry) => entry.node.id));
    const seenEdgeIds = new Set<string>();
    const connectedPairs = new Set<string>();
    const models: FlowMapEdgeModel[] = [];
    for (const item of focusGraph.edges) {
      const { edge } = item;
      if (!visibleIds.has(edge.from) || !visibleIds.has(edge.to)) continue;
      if (seenEdgeIds.has(edge.id)) continue;
      seenEdgeIds.add(edge.id);
      const fromNode = index.byId.get(edge.from);
      const toNode = index.byId.get(edge.to);
      const crossApp =
        edge.kind === "cross_app" ||
        Boolean(
          fromNode?.app_key &&
            toNode?.app_key &&
            fromNode.app_key !== toNode.app_key,
        );
      const external = item.external || crossApp;
      const kind = edge.kind ?? "related";
      const rawLabel = (edge.label ?? "").trim();
      const fallback = external
        ? t("brief.env.map.external")
        : kind === "navigation"
          ? flowMapEdgeKindLabel(kind)
          : "";
      const label = rawLabel || fallback || undefined;
      models.push({
        id: edge.id,
        source: edge.from,
        target: edge.to,
        kind,
        label,
        external,
      });
      connectedPairs.add(`${edge.from}\u0000${edge.to}`);
      connectedPairs.add(`${edge.to}\u0000${edge.from}`);
    }
    if (focusGraph.focus) {
      for (const entry of focusGraph.nodes) {
        if (entry.role !== "child") continue;
        const child = entry.node;
        const pairKey = `${focusGraph.focus.id}\u0000${child.id}`;
        if (connectedPairs.has(pairKey)) continue;
        models.push({
          id: `hierarchy:${focusGraph.focus.id}->${child.id}`,
          source: focusGraph.focus.id,
          target: child.id,
          kind: "hierarchy",
          external: false,
        });
      }
    }
    return models;
  }, [focusGraph, index, t]);

  const layout = React.useMemo(() => {
    const layoutNodes = focusGraph.nodes.map((entry) => ({
      id: entry.node.id,
      width: FLOWMAP_NODE_WIDTH,
      height: FLOWMAP_NODE_HEIGHT,
    }));
    const layoutEdges = edgeModels.map((edge) => ({
      source: edge.source,
      target: edge.target,
    }));
    return layoutFlowGraph(layoutNodes, layoutEdges, "TB");
  }, [focusGraph, edgeModels]);

  const flowNodes = React.useMemo<FlowMapNodeType[]>(() => {
    return focusGraph.nodes.map((entry) => {
      const { node, role, childCount } = entry;
      const position = layout.positions.get(node.id) ?? { x: 0, y: 0 };
      const kindLabel = flowMapKindMeta(node.kind).label;
      const statusLabel = node.status ? workspaceStateLabel(t, node.status) : undefined;
      const appLabel = appNameFor(node.app_key);
      const selected = selectedNodeId === node.id;
      const childCountLabel =
        childCount > 0 ? t("brief.env.map.childCount", { count: childCount }) : "";
      const ariaParts = [node.title, kindLabel];
      if (statusLabel) ariaParts.push(statusLabel);
      if (childCount > 0) ariaParts.push(childCountLabel);
      if (role === "external") ariaParts.push(t("brief.env.map.external"));
      const ariaLabel = ariaParts.join(" — ");
      const data: FlowMapNodeData = {
        nodeId: node.id,
        kind: node.kind || "other",
        kindLabel,
        title: node.title,
        statusLabel,
        appLabel: appLabel || undefined,
        role,
        childCount,
        childCountLabel,
        externalLabel: t("brief.env.map.external"),
        drillLabel: t("brief.env.map.drillDown"),
        ariaLabel,
        selected,
        onDrill: handleDrill,
      };
      return {
        id: node.id,
        type: "briefMapNode",
        position,
        width: FLOWMAP_NODE_WIDTH,
        height: FLOWMAP_NODE_HEIGHT,
        style: { width: FLOWMAP_NODE_WIDTH, height: FLOWMAP_NODE_HEIGHT },
        draggable: false,
        connectable: false,
        deletable: false,
        selected,
        ariaLabel,
        data,
      };
    });
  }, [focusGraph, layout, selectedNodeId, t, appNameFor, handleDrill]);

  const flowEdges = React.useMemo<FlowMapEdgeType[]>(() => {
    return edgeModels.map((edge) => {
      const highlighted = Boolean(
        selectedNodeId &&
          (edge.source === selectedNodeId || edge.target === selectedNodeId),
      );
      const kindLabel = flowMapEdgeKindLabel(edge.kind);
      const ariaLabel = edge.label ? `${kindLabel}: ${edge.label}` : kindLabel;
      const data: FlowMapEdgeData = {
        label: edge.label,
        kind: edge.kind,
        external: edge.external,
        highlighted,
      };
      return {
        id: edge.id,
        source: edge.source,
        target: edge.target,
        type: "briefMapEdge",
        selected: false,
        selectable: true,
        focusable: true,
        ariaLabel,
        markerEnd: {
          type: MarkerType.ArrowClosed,
          width: 14,
          height: 14,
          color: edge.external ? "var(--atrium-info)" : "var(--atrium-text-muted)",
        },
        data,
      };
    });
  }, [edgeModels, selectedNodeId]);

  const filterOptions = React.useMemo(() => {
    const apps = new Set<string>();
    const kinds = new Set<string>();
    const statuses = new Set<string>();
    for (const node of index.nodes) {
      if (node.app_key) apps.add(node.app_key);
      if (node.kind) kinds.add(node.kind);
      if (node.status) statuses.add(node.status);
    }
    for (const app of workspace.overview?.apps ?? []) {
      if (app.key) apps.add(app.key);
    }
    return {
      apps: [...apps].sort((left, right) =>
        appNameFor(left).localeCompare(appNameFor(right)),
      ),
      kinds: [...kinds].sort((left, right) =>
        flowMapKindLabel(left).localeCompare(flowMapKindLabel(right)),
      ),
      statuses: [...statuses].sort((left, right) => left.localeCompare(right)),
    };
  }, [index, workspace, appNameFor]);

  const trimmedQuery = query.trim();
  const searchActive =
    (trimmedQuery.length > 0 || Boolean(appFilter || kindFilter || statusFilter)) && !resultsHidden;
  const navigation = useMapSearch(searchActive, open => setResultsHidden(!open));
  const inspector = React.useRef<HTMLElement>(null);
  const focusInspector = React.useRef(false);
  React.useLayoutEffect(() => {
    if (focusInspector.current) inspector.current?.focus();
    focusInspector.current = false;
  }, [resultsHidden]);
  const searchResults = React.useMemo(() => {
    if (!searchActive) return [];
    return searchSpecNodes(index, trimmedQuery, {
      app_key: appFilter || undefined,
      kind: kindFilter || undefined,
      status: statusFilter || undefined,
    });
  }, [index, searchActive, trimmedQuery, appFilter, kindFilter, statusFilter]);
  const cappedResults = searchResults.slice(0, FLOWMAP_SEARCH_LIMIT);

  const selectedNode = selectedNodeId ? index.byId.get(selectedNodeId) ?? null : null;
  const selectedIsExternal = React.useMemo(() => {
    if (!selectedNode) return false;
    if (selectedNode.kind === "external") return true;
    return focusGraph.nodes.some(
      (entry) => entry.role === "external" && entry.node.id === selectedNode.id,
    );
  }, [focusGraph, selectedNode]);

  if (!hasNodes) {
    return (
      <div
        data-brief-map="true"
        data-brief-flowmap-empty="true"
        data-map-focus=""
        className="flex flex-col gap-2 rounded-md border border-dashed border-subtle bg-panel p-4"
      >
        <h2 className="text-sm font-semibold text-primary">{t("brief.env.map.title")}</h2>
        <p className="max-w-2xl text-xs leading-relaxed text-secondary">
          {t("brief.env.map.subtitle")}
        </p>
        <p
          data-brief-flowmap-empty-note="true"
          className="text-[11px] text-muted"
        >
          {t("brief.env.map.noResults")}
        </p>
      </div>
    );
  }

  return (
    <div
      data-brief-map="true"
      data-map-focus={effectiveFocusId ?? ""}
      className="flex min-h-0 flex-col gap-2.5"
    >
      <header className="flex flex-col gap-2 rounded-md border border-subtle bg-panel p-2.5">
        <div className="flex flex-wrap items-start justify-between gap-2">
          <div className="min-w-0 flex-1">
            <h2 className="text-sm font-semibold text-primary">{t("brief.env.map.title")}</h2>
            <p className="max-w-2xl text-[11px] leading-snug text-muted">
              {t("brief.env.map.subtitle")}
            </p>
          </div>
          <div
            data-map-coverage="true"
            data-coverage-linked={coverage.mockupCovered}
            data-coverage-total={coverage.mockupEligible}
            data-coverage-percent={coveragePercent}
            className="flex flex-wrap items-center gap-1.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-[11px] text-secondary"
          >
            <span className="font-medium text-primary">{t("brief.env.map.coverage")}</span>
            <span data-map-coverage-label="true">
              {t("brief.env.map.withMockup", {
                linked: coverage.mockupCovered,
                total: coverage.mockupEligible,
              })}
            </span>
            <Badge variant="outline" data-map-coverage-percent="true">
              {coveragePercent}%
            </Badge>
            <span className="text-muted">
              {coverage.totalNodes} {t("brief.env.map.nodes")} · {coverage.totalEdges}{" "}
              {t("brief.env.map.edges")}
            </span>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2" data-map-toolbar="true">
          <div className="relative min-w-52 flex-1">
            <Search
              className="pointer-events-none absolute left-2 top-1/2 size-3 -translate-y-1/2 text-muted"
              aria-hidden="true"
            />
            <Input
              ref={navigation.search}
              onKeyDown={navigation.onKeyDown}
              type="search"
              aria-label={t("brief.env.map.search")}
              placeholder={t("brief.env.map.searchPlaceholder")}
              value={query}
              onChange={(event) => {
                setQuery(event.target.value);
                setResultsHidden(false);
              }}
              data-map-search="true"
              className="pl-7"
            />
          </div>
          <div className="w-40">
            <Select
              aria-label={t("brief.env.map.app")}
              data-map-filter="app"
              value={appFilter}
              onChange={(event) => {
                setAppFilter(event.target.value);
                setResultsHidden(false);
              }}
            >
              <option value="">{t("brief.env.map.allApps")}</option>
              {filterOptions.apps.map((appKey) => (
                <option key={appKey} value={appKey}>
                  {appNameFor(appKey)}
                </option>
              ))}
            </Select>
          </div>
          <div className="w-36">
            <Select
              aria-label={t("brief.env.map.kind")}
              data-map-filter="kind"
              value={kindFilter}
              onChange={(event) => {
                setKindFilter(event.target.value);
                setResultsHidden(false);
              }}
            >
              <option value="">{t("brief.env.map.allKinds")}</option>
              {filterOptions.kinds.map((kind) => (
                <option key={kind} value={kind}>
                  {flowMapKindLabel(kind)}
                </option>
              ))}
            </Select>
          </div>
          <div className="w-36">
            <Select
              aria-label={t("brief.env.map.status")}
              data-map-filter="status"
              value={statusFilter}
              onChange={(event) => {
                setStatusFilter(event.target.value);
                setResultsHidden(false);
              }}
            >
              <option value="">{t("brief.env.map.allStatuses")}</option>
              {filterOptions.statuses.map((status) => (
                <option key={status} value={status}>
                  {workspaceStateLabel(t, status) || status}
                </option>
              ))}
            </Select>
          </div>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => {
              if (focusParentId) setFocusId(focusParentId);
            }}
            disabled={!focusParentId}
            data-map-up="true"
          >
            <ArrowUp className="size-3" aria-hidden="true" />
            {t("brief.env.map.back")}
          </Button>
        </div>
      </header>

      <nav
        aria-label={t("brief.env.map.title")}
        data-map-breadcrumbs="true"
        className="flex flex-wrap items-center gap-1 rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-[11px]"
      >
        {focusGraph.breadcrumbs.map((crumb, crumbIndex) => {
          const isCurrent = crumb.id === effectiveFocusId;
          return (
            <React.Fragment key={crumb.id}>
              {crumbIndex > 0 ? (
                <ChevronRight className="size-3 shrink-0 text-muted" aria-hidden="true" />
              ) : null}
              <button
                type="button"
                data-map-breadcrumb={crumb.id}
                aria-current={isCurrent ? "page" : undefined}
                onClick={() => setFocusId(crumb.id)}
                className={cn(
                  "max-w-56 truncate rounded-sm px-1.5 py-0.5 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                  isCurrent
                    ? "bg-selected font-semibold text-primary"
                    : "text-secondary hover:bg-hover hover:text-primary",
                )}
              >
                {crumb.title}
              </button>
            </React.Fragment>
          );
        })}
      </nav>

      <div className="grid grid-cols-1 gap-3 lg:grid-cols-[minmax(0,1.45fr)_minmax(320px,1fr)]">
        <div className="flex min-w-0 flex-col gap-2">
          {searchActive ? (
            <section
              ref={navigation.results}
              onKeyDown={navigation.onKeyDown}
              aria-label={t("brief.env.map.searchResults")}
              data-map-search-results="true"
              className="rounded-md border border-subtle bg-panel p-2"
            >
              <div className="mb-1.5 flex flex-wrap items-center justify-between gap-2">
                <h3 className="text-xs font-semibold text-primary">
                  {t("brief.env.map.searchResults")}
                </h3>
                <span
                  data-map-result-count={searchResults.length}
                  role="status"
                  className="text-[10px] text-muted"
                >
                  {t("brief.env.catalog.rows", {
                    shown: cappedResults.length,
                    total: searchResults.length,
                  })}
                </span>
              </div>
              {searchResults.length === 0 ? (
                <p data-map-no-results="true" className="text-[11px] text-secondary">
                  {t("brief.env.map.noResults")}
                </p>
              ) : (
                <ul className="max-h-52 space-y-1 overflow-y-auto pr-1">
                  {cappedResults.map((result) => {
                    const meta = flowMapKindMeta(result.kind);
                    const pathLabel = ancestorsOf(index, result.id)
                      .map((ancestor) => ancestor.title)
                      .join(" / ");
                    const appLabel = appNameFor(result.app_key);
                    return (
                      <li key={result.id}>
                        <button
                          type="button"
                          data-map-result={result.id}
                          data-map-result-kind={result.kind}
                          onClick={() => {
                            focusInspector.current = true;
                            handleOpenNode(result.id);
                            setResultsHidden(true);
                          }}
                          className="flex w-full min-w-0 flex-col gap-0.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-left hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                        >
                          <span className="flex w-full min-w-0 items-center gap-1.5">
                            <Badge variant="outline" className={meta.badgeClass}>
                              {meta.label}
                            </Badge>
                            <span className="min-w-0 flex-1 truncate text-[11px] font-medium text-primary">
                              {result.title}
                            </span>
                            {appLabel ? (
                              <span className="max-w-1/3 truncate text-[10px] text-muted">{appLabel}</span>
                            ) : null}
                          </span>
                          <span
                            data-map-result-path="true"
                            className="max-w-full truncate text-[10px] text-muted"
                            title={pathLabel}
                          >
                            {pathLabel}
                          </span>
                        </button>
                      </li>
                    );
                  })}
                </ul>
              )}
            </section>
          ) : null}

          {focusGraph.hiddenChildren > 0 ? (
            <p
              role="note"
              data-map-hidden-children={focusGraph.hiddenChildren}
              className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1 text-[11px] text-warning"
            >
              {t("brief.env.map.hiddenChildren", { count: focusGraph.hiddenChildren })}
            </p>
          ) : null}

          <div
            data-map-canvas="true"
            onKeyDownCapture={handleCanvasKeyDown}
            className="h-[560px] min-h-[360px] w-full overflow-hidden rounded-md border border-subtle bg-canvas"
          >
            <ReactFlow
              key={effectiveFocusId ?? "no-focus"}
              nodes={flowNodes}
              edges={flowEdges}
              nodeTypes={FLOWMAP_NODE_TYPES}
              edgeTypes={FLOWMAP_EDGE_TYPES}
              onNodeClick={(_, node) => setSelectedNodeId(node.id)}
              onNodeDoubleClick={(_, node) => handleDrill(node.id)}
              onEdgeClick={(_, edge) => setSelectedNodeId(edge.source)}
              onPaneClick={() => setSelectedNodeId(null)}
              nodesDraggable={false}
              nodesConnectable={false}
              nodesFocusable={true}
              edgesFocusable={true}
              elementsSelectable={true}
              panOnDrag={true}
              zoomOnDoubleClick={false}
              fitView
              fitViewOptions={{ padding: 0.2, maxZoom: 1 }}
              minZoom={0.15}
              maxZoom={1.75}
              aria-label={t("brief.env.map.title")}
              className="bg-canvas"
            >
              <Background gap={20} size={1} color="var(--atrium-border-subtle)" />
              <Controls showInteractive={false} position="bottom-left" />
              <MiniMap
                pannable
                zoomable
                position="bottom-right"
                nodeColor={flowMapMiniMapNodeColor}
                nodeStrokeColor="var(--atrium-border-strong)"
                nodeBorderRadius={4}
                maskColor="var(--atrium-bg-canvas)"
                style={{ width: 132, height: 84, backgroundColor: "var(--atrium-bg-panel)" }}
              />
            </ReactFlow>
          </div>

          <div
            data-map-legend="true"
            className="flex flex-wrap items-center gap-x-2.5 gap-y-1 rounded-sm border border-subtle bg-panel px-2 py-1.5 text-[10px] text-secondary"
          >
            <span className="font-semibold text-primary">{t("brief.env.map.legend")}</span>
            {FLOWMAP_LEGEND_KINDS.map((kind) => {
              const meta = flowMapKindMeta(kind);
              return (
                <span key={kind} className="inline-flex items-center gap-1">
                  <span
                    className={cn(
                      "inline-flex size-2.5 items-center justify-center rounded-sm border",
                      meta.badgeClass,
                    )}
                    aria-hidden="true"
                  />
                  {meta.label}
                </span>
              );
            })}
            <span className="inline-flex items-center gap-1">
              <span
                className="inline-block h-0 w-4 border-t border-dashed border-strong"
                aria-hidden="true"
              />
              {t("brief.env.map.external")}
            </span>
          </div>
        </div>

        <aside ref={inspector} tabIndex={-1} className="min-w-0 [overflow-wrap:anywhere]" aria-label={t("brief.env.map.selected")}>
          <MapInspector
            workspace={workspace}
            index={index}
            t={t}
            node={selectedNode}
            isExternal={selectedIsExternal}
            appNameFor={appNameFor}
            onOpenNode={handleOpenNode}
            onDrillNode={handleDrill}
          />
        </aside>
      </div>
    </div>
  );
}

import * as React from "react";
import {
  observeElementRect,
  useVirtualizer,
  type Virtualizer,
} from "@tanstack/react-virtual";
import { ChevronDown, ChevronRight, Link2, Monitor } from "lucide-react";
import {
  Badge,
  Button,
  Input,
  Panel,
  PanelBody,
  PanelHeader,
  Select,
  Textarea,
  cn,
} from "@atrium/ui";

import { BriefMockupPreview } from "./BriefMockupPreview";
import {
  buildSpecIndex,
  expandedAncestorsFor,
  flattenSpecTree,
  relatedNodesFor,
  resolveNodeScreen,
  specCoverage,
  type BriefSpecIndex,
  type FlattenedSpecRow,
  type SpecSearchFilters,
} from "./spec";
import type { BriefSpecNode } from "./types";
import {
  safeHttpUrl,
  workspaceStateLabel,
  workspaceStateTone,
  type WorkspaceSectionProps,
} from "./workspace";

export const CATALOG_ROW_HEIGHT = 30;
export const CATALOG_OVERSCAN = 10;
export const CATALOG_TREE_HEIGHT = 560;

const FALLBACK_VIEWPORT_WIDTH = 720;
const COMMON_NODE_STATUSES = ["draft", "in_progress", "in_review", "approved", "blocked", "done"];

/**
 * Virtualizer rect observer that stays usable in environments where layout metrics are zero
 * (jsdom / SSR-like test runners). Real browsers always report the measured size and are
 * untouched.
 */
function observeCatalogRect(
  instance: Virtualizer<HTMLDivElement, HTMLDivElement>,
  callback: (rect: { width: number; height: number }) => void,
): (() => void) | undefined {
  return observeElementRect(instance, (rect) => {
    if (rect.height > 0) {
      callback(rect);
    } else {
      callback({
        width: rect.width > 0 ? rect.width : FALLBACK_VIEWPORT_WIDTH,
        height: CATALOG_TREE_HEIGHT,
      });
    }
  });
}

function defaultExpandedIds(index: BriefSpecIndex): Set<string> {
  const expanded = new Set<string>();
  const visit = (nodeId: string, depth: number) => {
    if (depth > 1) return;
    const children = index.childrenByParent.get(nodeId) ?? [];
    if (children.length === 0) return;
    expanded.add(nodeId);
    if (depth === 0) {
      for (const child of children) visit(child.id, depth + 1);
    }
  };
  for (const rootId of index.rootIds) visit(rootId, 0);
  return expanded;
}

function statusDotClass(status?: string | null): string {
  switch (workspaceStateTone(status)) {
    case "success":
      return "bg-success";
    case "info":
      return "bg-info";
    case "warning":
      return "bg-warning";
    case "danger":
      return "bg-danger";
    default:
      return "bg-muted";
  }
}

function appLabelForNode(
  appNames: ReadonlyMap<string, string>,
  appKey?: string,
): string {
  if (!appKey) return "";
  return appNames.get(appKey) ?? appKey;
}

/**
 * v2 functional catalog: a virtualized hierarchical tree of `spec_nodes` with search, filters and
 * a traceable detail panel (editable fields, hierarchy/edge navigation, sources and mockup).
 */
export function BriefEnvironmentCatalog({
  workspace,
  t,
  disabled,
  onChange,
  selectedNodeId: sharedSelectedNodeId,
  onSelectNode,
  appFilterRequest, designAction,
}: WorkspaceSectionProps) {
  const index = React.useMemo(
    () => buildSpecIndex(workspace),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [workspace.spec_nodes, workspace.spec_edges, workspace.screens, workspace.overview?.sources],
  );

  const [expanded, setExpanded] = React.useState<Set<string>>(() =>
    defaultExpandedIds(index),
  );
  const [selectedId, setSelectedIdState] = React.useState<string | null>(() =>
    sharedSelectedNodeId && index.byId.has(sharedSelectedNodeId)
      ? sharedSelectedNodeId
      : index.rootIds[0] ?? index.nodes[0]?.id ?? null,
  );
  const setSelectedId = React.useCallback(
    (nextId: string | null, notify = true) => {
      setSelectedIdState(nextId);
      if (notify) onSelectNode?.(nextId);
    },
    [onSelectNode],
  );
  const lastSharedSelectionRef = React.useRef<string | null>(null);
  const [query, setQuery] = React.useState("");
  const [appFilter, setAppFilter] = React.useState(() => appFilterRequest?.appKey ?? "");
  const [kindFilter, setKindFilter] = React.useState("");
  const [statusFilter, setStatusFilter] = React.useState("");
  const [withMockup, setWithMockup] = React.useState(false);
  const [withSources, setWithSources] = React.useState(false);
  const [revealRequest, setRevealRequest] = React.useState<{ id: string; nonce: number } | null>(
    null,
  );
  const [pendingFocusId, setPendingFocusId] = React.useState<string | null>(null);
  const revealNonceRef = React.useRef(0);
  const scrollRef = React.useRef<HTMLDivElement | null>(null);
  const initializedRef = React.useRef(index.nodes.length > 0);

  const filters = React.useMemo<SpecSearchFilters>(
    () => ({
      ...(appFilter ? { app_key: appFilter } : {}),
      ...(kindFilter ? { kind: kindFilter } : {}),
      ...(statusFilter ? { status: statusFilter } : {}),
      withScreen: withMockup,
      withSources,
    }),
    [appFilter, kindFilter, statusFilter, withMockup, withSources],
  );

  const filteringActive =
    query.trim().length > 0 ||
    Boolean(appFilter || kindFilter || statusFilter || withMockup || withSources);

  const rows = React.useMemo(
    () => flattenSpecTree(index, expanded, query, filters),
    [index, expanded, query, filters],
  );

  const coverage = React.useMemo(() => specCoverage(workspace, index), [workspace, index]);
  const openQuestions = workspace.overview?.open_questions?.length ?? 0;

  const appNames = React.useMemo(() => {
    const map = new Map<string, string>();
    for (const app of workspace.overview?.apps ?? []) {
      if (app.key) map.set(app.key, app.name || app.key);
    }
    for (const node of index.nodes) {
      if (node.app_key && !map.has(node.app_key)) map.set(node.app_key, node.app_key);
    }
    return map;
  }, [workspace.overview?.apps, index.nodes]);

  const appOptions = React.useMemo(() => {
    const keys = new Set<string>();
    for (const app of workspace.overview?.apps ?? []) {
      if (app.key) keys.add(app.key);
    }
    for (const node of index.nodes) {
      if (node.app_key) keys.add(node.app_key);
    }
    return Array.from(keys)
      .sort((left, right) => left.localeCompare(right))
      .map((key) => ({ key, label: appNames.get(key) ?? key }));
  }, [workspace.overview?.apps, index.nodes, appNames]);

  const kindOptions = React.useMemo(
    () => Array.from(new Set(index.nodes.map((node) => node.kind).filter(Boolean))).sort(),
    [index],
  );

  const statusOptions = React.useMemo(
    () =>
      Array.from(
        new Set(
          index.nodes
            .map((node) => node.status)
            .filter((status): status is string => Boolean(status)),
        ),
      ).sort(),
    [index],
  );

  const selectedNode = selectedId ? index.byId.get(selectedId) ?? null : null;
  const selectedChildren = selectedNode
    ? index.childrenByParent.get(selectedNode.id) ?? []
    : [];
  const selectedParent =
    selectedNode?.parent_id ? index.byId.get(selectedNode.parent_id) ?? null : null;
  const related = selectedNode ? relatedNodesFor(index, selectedNode.id) : null;
  const selectedScreen = selectedNode ? resolveNodeScreen(index, selectedNode) : null;
  const mockupAppKey = selectedScreen?.app_key ?? selectedNode?.app_key;
  const mockupAppName = mockupAppKey ? appLabelForNode(appNames, mockupAppKey) : undefined;

  const detailStatusOptions = React.useMemo(() => {
    const values = new Set<string>([...COMMON_NODE_STATUSES, ...statusOptions]);
    if (selectedNode?.status) values.add(selectedNode.status);
    return Array.from(values);
  }, [statusOptions, selectedNode?.status]);

  const virtualizer = useVirtualizer<HTMLDivElement, HTMLDivElement>({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => CATALOG_ROW_HEIGHT,
    overscan: CATALOG_OVERSCAN,
    getItemKey: (rowIndex) => rows[rowIndex]?.node.id ?? rowIndex,
    initialRect: { width: FALLBACK_VIEWPORT_WIDTH, height: CATALOG_TREE_HEIGHT },
    observeElementRect: observeCatalogRect,
  });

  // If the workspace arrives asynchronously (empty first render), initialize once nodes exist.
  React.useEffect(() => {
    if (initializedRef.current) return;
    if (index.nodes.length === 0) return;
    initializedRef.current = true;
    setExpanded(defaultExpandedIds(index));
    setSelectedIdState(index.rootIds[0] ?? index.nodes[0]?.id ?? null);
  }, [index]);

  React.useEffect(() => {
    if (!revealRequest) return;
    const targetIndex = rows.findIndex((row) => row.node.id === revealRequest.id);
    if (targetIndex < 0) return;
    virtualizer.scrollToIndex(targetIndex, { align: "center" });
    setRevealRequest(null);
  }, [revealRequest, rows, virtualizer]);

  // Apply an app-card drill-down from Overview (pre-filter Catalog and select the app root).
  React.useEffect(() => {
    if (!appFilterRequest?.appKey) return;
    setQuery("");
    setKindFilter("");
    setStatusFilter("");
    setWithMockup(false);
    setWithSources(false);
    setAppFilter(appFilterRequest.appKey);
    const appNode =
      index.nodes.find(
        (node) => node.kind === "app" && node.app_key === appFilterRequest.appKey,
      ) ?? null;
    if (appNode) {
      setSelectedIdState(appNode.id);
      setPendingFocusId(appNode.id);
    }
    // Only re-apply when a new drill-down request arrives.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [appFilterRequest]);

  // Reflect a node selected in the Functional map (shared selection) once.
  React.useEffect(() => {
    if (sharedSelectedNodeId === lastSharedSelectionRef.current) return;
    lastSharedSelectionRef.current = sharedSelectedNodeId ?? null;
    if (!sharedSelectedNodeId || !index.byId.has(sharedSelectedNodeId)) return;
    setSelectedIdState(sharedSelectedNodeId);
    const ancestors = expandedAncestorsFor(index, sharedSelectedNodeId);
    if (ancestors.length > 0) {
      setExpanded((previous) => {
        let next: Set<string> | null = null;
        for (const ancestorId of ancestors) {
          if (previous.has(ancestorId)) continue;
          if (!next) next = new Set(previous);
          next.add(ancestorId);
        }
        return next ?? previous;
      });
    }
    setPendingFocusId(sharedSelectedNodeId);
  }, [sharedSelectedNodeId, index]);

  // Reconcile local selection/focus when a reload/restore removes nodes.
  React.useEffect(() => {
    if (index.nodes.length === 0) return;
    if (!selectedId || !index.byId.has(selectedId)) {
      // Never bounce an externally removed selection back into the parent.
      setSelectedId(index.rootIds[0] ?? index.nodes[0]?.id ?? null, false);
      setPendingFocusId(null);
    }
  }, [index, selectedId, setSelectedId]);

  const virtualRangeKey = virtualizer
    .getVirtualItems()
    .map((item) => item.index)
    .join(",");

  // Focus a row only after virtualization has mounted it (Home/End/deep jumps mount asynchronously).
  React.useLayoutEffect(() => {
    if (!pendingFocusId) return;
    const element = scrollRef.current?.querySelector<HTMLElement>(
      `[data-brief-catalog-row="${pendingFocusId}"]`,
    );
    if (!element) return;
    element.focus({ preventScroll: true });
    setPendingFocusId(null);
  }, [pendingFocusId, virtualRangeKey, rows, selectedId]);

  const setNodeExpanded = (id: string, expand: boolean) => {
    setExpanded((previous) => {
      if (previous.has(id) === expand) return previous;
      const next = new Set(previous);
      if (expand) next.add(id);
      else next.delete(id);
      return next;
    });
  };

  const expandAncestors = (id: string) => {
    const ancestors = expandedAncestorsFor(index, id);
    if (ancestors.length === 0) return;
    setExpanded((previous) => {
      let next: Set<string> | null = null;
      for (const ancestorId of ancestors) {
        if (previous.has(ancestorId)) continue;
        if (!next) next = new Set(previous);
        next.add(ancestorId);
      }
      return next ?? previous;
    });
  };

  const clearFilters = () => {
    setQuery("");
    setAppFilter("");
    setKindFilter("");
    setStatusFilter("");
    setWithMockup(false);
    setWithSources(false);
  };

  const expandAll = () => {
    const all = new Set<string>();
    for (const node of index.nodes) {
      if ((index.childrenByParent.get(node.id)?.length ?? 0) > 0) all.add(node.id);
    }
    setExpanded(all);
  };

  const collapseAll = () => {
    setExpanded(new Set());
  };

  const selectRowAt = (rowIndex: number) => {
    const target = rows[rowIndex];
    if (!target) return;
    setSelectedId(target.node.id);
    expandAncestors(target.node.id);
    setPendingFocusId(target.node.id);
    virtualizer.scrollToIndex(rowIndex, { align: "auto" });
  };

  const handleRowClick = (row: FlattenedSpecRow) => {
    setSelectedId(row.node.id);
    expandAncestors(row.node.id);
    setPendingFocusId(null);
  };

  const revealNode = (id: string) => {
    const node = index.byId.get(id);
    if (!node) return;
    setSelectedId(id);
    expandAncestors(id);
    if (filteringActive && !rows.some((row) => row.node.id === id)) {
      clearFilters();
    }
    revealNonceRef.current += 1;
    setRevealRequest({ id, nonce: revealNonceRef.current });
  };

  const updateNode = (nodeId: string, mutator: (draft: BriefSpecNode) => void) => {
    if (disabled) return;
    // Path-copy only the changed node: preserve screens/edges/overview identities so the
    // linked mockup iframe does not regenerate on every keystroke in a large v2 workspace.
    const nodes = Array.isArray(workspace.spec_nodes) ? workspace.spec_nodes : [];
    let changed = false;
    const nextNodes = nodes.map((node) => {
      if (!node || typeof node !== "object" || node.id !== nodeId) return node;
      const copy = JSON.parse(JSON.stringify(node)) as BriefSpecNode;
      mutator(copy);
      changed = true;
      return copy;
    });
    if (!changed) return;
    onChange({ ...workspace, spec_nodes: nextNodes });
  };

  const handleRowKeyDown = (
    event: React.KeyboardEvent<HTMLDivElement>,
    row: FlattenedSpecRow,
    rowIndex: number,
  ) => {
    if (event.target !== event.currentTarget) return;
    switch (event.key) {
      case "ArrowDown": {
        event.preventDefault();
        if (rowIndex < rows.length - 1) selectRowAt(rowIndex + 1);
        break;
      }
      case "ArrowUp": {
        event.preventDefault();
        if (rowIndex > 0) selectRowAt(rowIndex - 1);
        break;
      }
      case "Home": {
        event.preventDefault();
        if (rows.length > 0) selectRowAt(0);
        break;
      }
      case "End": {
        event.preventDefault();
        if (rows.length > 0) selectRowAt(rows.length - 1);
        break;
      }
      case "ArrowRight": {
        event.preventDefault();
        if (!row.hasChildren) break;
        if (row.collapsed) {
          setNodeExpanded(row.node.id, true);
        } else if (rows[rowIndex + 1]?.node.parent_id === row.node.id) {
          selectRowAt(rowIndex + 1);
        }
        break;
      }
      case "ArrowLeft": {
        event.preventDefault();
        if (row.hasChildren && !row.collapsed) {
          setNodeExpanded(row.node.id, false);
        } else if (row.node.parent_id) {
          const parentIndex = rows.findIndex(
            (candidate) => candidate.node.id === row.node.parent_id,
          );
          if (parentIndex >= 0) selectRowAt(parentIndex);
        }
        break;
      }
      case "Enter": {
        event.preventDefault();
        setSelectedId(row.node.id);
        if (row.hasChildren) setNodeExpanded(row.node.id, row.collapsed);
        break;
      }
      case " ": {
        event.preventDefault();
        setSelectedId(row.node.id);
        break;
      }
      default:
        break;
    }
  };

  if (index.nodes.length === 0) {
    return (
      <div className="space-y-3" data-brief-catalog="true" data-brief-catalog-empty-state="true">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-sm font-semibold text-primary" data-brief-catalog-title="true">
            {t("brief.env.catalog.title")}
          </h2>
        </div>
        <Panel bordered>
          <PanelBody className="p-4 text-xs text-secondary">
            <p data-brief-catalog-empty="true">{t("brief.env.catalog.empty")}</p>
          </PanelBody>
        </Panel>
      </div>
    );
  }

  const virtualItems = virtualizer.getVirtualItems();
  const totalSize = virtualizer.getTotalSize();

  return (
    <div className="space-y-3" data-brief-catalog="true">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="text-sm font-semibold text-primary" data-brief-catalog-title="true">
            {t("brief.env.catalog.title")}
          </h2>
          <div
            className="flex flex-wrap items-center gap-2 text-[11px] text-secondary"
            data-brief-catalog-coverage="true"
          >
            <span className="font-medium text-primary">{t("brief.env.map.coverage")}:</span>
            <span data-brief-catalog-coverage-value={`${coverage.mockupCovered}/${coverage.mockupEligible}`}>
              {t("brief.env.map.withMockup", {
                linked: coverage.mockupCovered,
                total: coverage.mockupEligible,
              })}
            </span>
            {openQuestions > 0 ? (
              <span data-brief-catalog-open-questions={openQuestions}>
                {openQuestions} · {t("brief.env.steps.questions")}
              </span>
            ) : null}
          </div>
        </div>
        <Badge variant="outline" data-brief-catalog-count="true">
          {t("brief.env.catalog.rows", { shown: rows.length, total: index.nodes.length })}
        </Badge>
      </div>

      <div
        className="flex flex-wrap items-center gap-1.5"
        data-brief-catalog-toolbar="true"
      >
        <div className="min-w-48 flex-1">
          <Input
            type="search"
            aria-label={t("brief.env.map.search")}
            placeholder={t("brief.env.catalog.searchPlaceholder")}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            data-brief-catalog-search="true"
          />
        </div>
        <div className="w-36">
          <Select
            aria-label={t("brief.env.map.app")}
            value={appFilter}
            onChange={(event) => setAppFilter(event.target.value)}
            data-brief-catalog-filter="app"
          >
            <option value="">{t("brief.env.map.allApps")}</option>
            {appOptions.map((option) => (
              <option key={option.key} value={option.key}>
                {option.label}
              </option>
            ))}
          </Select>
        </div>
        <div className="w-32">
          <Select
            aria-label={t("brief.env.map.kind")}
            value={kindFilter}
            onChange={(event) => setKindFilter(event.target.value)}
            data-brief-catalog-filter="kind"
          >
            <option value="">{t("brief.env.catalog.allKinds")}</option>
            {kindOptions.map((kind) => (
              <option key={kind} value={kind}>
                {kind}
              </option>
            ))}
          </Select>
        </div>
        <div className="w-32">
          <Select
            aria-label={t("brief.env.map.status")}
            value={statusFilter}
            onChange={(event) => setStatusFilter(event.target.value)}
            data-brief-catalog-filter="status"
          >
            <option value="">{t("brief.env.catalog.allStatuses")}</option>
            {statusOptions.map((status) => (
              <option key={status} value={status}>
                {workspaceStateLabel(t, status) || status}
              </option>
            ))}
          </Select>
        </div>
        <Button
          size="xs"
          variant={withMockup ? "primary" : "secondary"}
          aria-pressed={withMockup}
          onClick={() => setWithMockup((value) => !value)}
          data-brief-catalog-filter-toggle="withMockup"
        >
          <Monitor className="size-3" aria-hidden="true" />
          {t("brief.env.catalog.withMockup")}
        </Button>
        <Button
          size="xs"
          variant={withSources ? "primary" : "secondary"}
          aria-pressed={withSources}
          onClick={() => setWithSources((value) => !value)}
          data-brief-catalog-filter-toggle="withSources"
        >
          <Link2 className="size-3" aria-hidden="true" />
          {t("brief.env.catalog.withSources")}
        </Button>
        <Button
          size="xs"
          variant="secondary"
          onClick={expandAll}
          data-brief-catalog-expand-all="true"
        >
          {t("brief.env.catalog.expandAll")}
        </Button>
        <Button
          size="xs"
          variant="secondary"
          onClick={collapseAll}
          data-brief-catalog-collapse-all="true"
        >
          {t("brief.env.catalog.collapseAll")}
        </Button>
      </div>

      <div className="grid gap-3 lg:grid-cols-[minmax(0,1fr)_380px]">
        <Panel bordered data-brief-catalog-panel="tree">
          <PanelHeader
            title={t("brief.env.catalog.title")}
            actions={<Badge variant="outline">{rows.length}</Badge>}
          />
          <PanelBody className="p-0">
            <div
              ref={scrollRef}
              role="tree"
              aria-label={t("brief.env.catalog.title")}
              data-brief-catalog-tree="true"
              className="relative h-[560px] overflow-auto bg-panel"
            >
              {rows.length === 0 ? (
                <div
                  className="flex h-full items-center justify-center p-4 text-center text-xs text-secondary"
                  data-brief-catalog-no-results="true"
                >
                  {t("brief.env.catalog.empty")}
                </div>
              ) : (
                <div
                  role="presentation"
                  style={{ height: `${totalSize}px`, position: "relative", width: "100%" }}
                >
                  {virtualItems.map((virtualItem) => {
                    const row = rows[virtualItem.index];
                    if (!row) return null;
                    const node = row.node;
                    const isSelected = selectedNode?.id === node.id;
                    const screenLinked = Boolean(resolveNodeScreen(index, node));
                    const hasSources = (node.source_refs?.length ?? 0) > 0;
                    const statusLabel = node.status
                      ? workspaceStateLabel(t, node.status) || node.status
                      : "";
                    return (
                      <div
                        key={virtualItem.key}
                        role="treeitem"
                        data-brief-catalog-row={node.id}
                        data-brief-catalog-index={virtualItem.index}
                        data-depth={row.depth}
                        data-kind={node.kind}
                        data-app={node.app_key ?? ""}
                        data-status={node.status ?? ""}
                        data-selected={isSelected ? "true" : "false"}
                        data-has-mockup={screenLinked ? "true" : "false"}
                        data-has-sources={hasSources ? "true" : "false"}
                        aria-level={row.depth + 1}
                        aria-expanded={row.hasChildren ? !row.collapsed : undefined}
                        aria-selected={isSelected}
                        aria-posinset={virtualItem.index + 1}
                        aria-setsize={rows.length}
                        tabIndex={isSelected ? 0 : -1}
                        onClick={() => handleRowClick(row)}
                        onKeyDown={(event) =>
                          handleRowKeyDown(event, row, virtualItem.index)
                        }
                        style={{
                          position: "absolute",
                          top: 0,
                          left: 0,
                          width: "100%",
                          height: `${virtualItem.size}px`,
                          transform: `translateY(${virtualItem.start}px)`,
                          paddingLeft: `${6 + row.depth * 14}px`,
                        }}
                        className={cn(
                          "flex cursor-pointer items-center gap-1.5 pr-2 text-xs outline-none transition-colors focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-focus-ring",
                          isSelected
                            ? "bg-selected text-primary"
                            : "text-secondary hover:bg-hover hover:text-primary",
                        )}
                      >
                        {row.hasChildren ? (
                          <button
                            type="button"
                            data-brief-catalog-toggle={node.id}
                            aria-label={`${
                              row.collapsed
                                ? t("brief.env.data.expand")
                                : t("brief.env.data.collapse")
                            }: ${node.title || node.id}`}
                            aria-expanded={!row.collapsed}
                            onClick={(event) => {
                              event.stopPropagation();
                              setNodeExpanded(node.id, row.collapsed);
                            }}
                            className="flex size-4 shrink-0 items-center justify-center rounded-sm text-muted hover:bg-active hover:text-primary focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-focus-ring"
                          >
                            {row.collapsed ? (
                              <ChevronRight className="size-3" aria-hidden="true" />
                            ) : (
                              <ChevronDown className="size-3" aria-hidden="true" />
                            )}
                          </button>
                        ) : (
                          <span aria-hidden="true" className="size-4 shrink-0" />
                        )}
                        <Badge
                          variant="outline"
                          data-brief-catalog-kind={node.kind}
                          className="max-w-20 shrink-0 truncate px-1 py-0 font-mono text-[9px] uppercase"
                        >
                          {node.kind}
                        </Badge>
                        <span
                          className="min-w-0 flex-1 truncate font-medium"
                          title={node.title}
                          data-brief-catalog-row-title={node.id}
                        >
                          {node.title || node.id}
                        </span>
                        {screenLinked ? (
                          <span
                            className="shrink-0 text-info"
                            title={t("brief.env.mockup.title")}
                            data-brief-catalog-row-mockup="true"
                          >
                            <Monitor className="size-3" aria-hidden="true" />
                          </span>
                        ) : null}
                        {hasSources ? (
                          <span
                            className="shrink-0 text-muted"
                            title={t("brief.env.prototype.sourceRefs")}
                            data-brief-catalog-row-sources="true"
                          >
                            <Link2 className="size-3" aria-hidden="true" />
                          </span>
                        ) : null}
                        <span
                          className={cn(
                            "size-1.5 shrink-0 rounded-full",
                            statusDotClass(node.status),
                          )}
                          title={statusLabel}
                          data-brief-catalog-row-status={node.status ?? ""}
                        />
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </PanelBody>
        </Panel>

        <Panel bordered data-brief-catalog-detail-panel="true">
          <PanelHeader
            title={t("brief.env.catalog.detail")}
            actions={
              selectedNode ? (
                <Badge variant="outline" className="font-mono">
                  {selectedNode.id}
                </Badge>
              ) : null
            }
          />
          <PanelBody className="p-3">
            {!selectedNode ? (
              <p className="text-xs text-secondary">{t("brief.env.steps.noSelection")}</p>
            ) : (
              <div className="space-y-3" data-brief-catalog-detail={selectedNode.id}>
                <div className="flex flex-wrap items-center gap-1.5">
                  <Badge
                    variant="outline"
                    className="font-mono uppercase"
                    data-brief-catalog-detail-kind={selectedNode.kind}
                  >
                    {selectedNode.kind}
                  </Badge>
                  <Badge
                    variant="outline"
                    data-brief-catalog-detail-app={selectedNode.app_key ?? ""}
                    title={selectedNode.app_key ?? undefined}
                  >
                    {selectedNode.app_key
                      ? appLabelForNode(appNames, selectedNode.app_key)
                      : "—"}
                  </Badge>
                  <Badge
                    variant={workspaceStateTone(selectedNode.status)}
                    data-brief-catalog-detail-status={selectedNode.status ?? ""}
                  >
                    {selectedNode.status
                      ? workspaceStateLabel(t, selectedNode.status) || selectedNode.status
                      : "—"}
                  </Badge>
                  {designAction?.(selectedNode.id, "catalog")}
                  {selectedNode.route ? (
                    <code
                      className="truncate font-mono text-[11px] text-secondary"
                      data-brief-catalog-detail-route={selectedNode.route}
                      title={selectedNode.route}
                    >
                      {selectedNode.route}
                    </code>
                  ) : null}
                </div>

                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.env.steps.titleField")}</span>
                  <Input
                    aria-label={t("brief.env.steps.titleField")}
                    value={selectedNode.title}
                    disabled={disabled}
                    data-brief-catalog-title-input="true"
                    onChange={(event) => {
                      const value = event.target.value;
                      updateNode(selectedNode.id, (draft) => {
                        draft.title = value;
                      });
                    }}
                  />
                </label>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.env.steps.summary")}</span>
                  <Textarea
                    aria-label={t("brief.env.steps.summary")}
                    rows={2}
                    value={selectedNode.summary ?? ""}
                    disabled={disabled}
                    data-brief-catalog-summary-input="true"
                    onChange={(event) => {
                      const value = event.target.value;
                      updateNode(selectedNode.id, (draft) => {
                        draft.summary = value;
                      });
                    }}
                  />
                </label>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.env.steps.detail")}</span>
                  <Textarea
                    aria-label={t("brief.env.steps.detail")}
                    rows={3}
                    value={selectedNode.detail ?? ""}
                    disabled={disabled}
                    data-brief-catalog-detail-input="true"
                    onChange={(event) => {
                      const value = event.target.value;
                      updateNode(selectedNode.id, (draft) => {
                        draft.detail = value;
                      });
                    }}
                  />
                </label>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.env.steps.status")}</span>
                  <Select
                    aria-label={t("brief.env.steps.status")}
                    value={selectedNode.status ?? ""}
                    disabled={disabled}
                    data-brief-catalog-status-input="true"
                    onChange={(event) => {
                      const value = event.target.value;
                      updateNode(selectedNode.id, (draft) => {
                        if (value) draft.status = value;
                        else delete draft.status;
                      });
                    }}
                  >
                    <option value="">{t("brief.editor.none")}</option>
                    {detailStatusOptions.map((status) => (
                      <option key={status} value={status}>
                        {workspaceStateLabel(t, status) || status}
                      </option>
                    ))}
                  </Select>
                </label>

                {selectedNode.tags && selectedNode.tags.length > 0 ? (
                  <div className="flex flex-wrap gap-1" data-brief-catalog-tags="true">
                    {selectedNode.tags.map((tag) => (
                      <Badge key={tag} variant="outline">
                        {tag}
                      </Badge>
                    ))}
                  </div>
                ) : null}

                {selectedParent ? (
                  <div className="space-y-1">
                    <span className="block text-[11px] font-medium text-secondary">
                      {t("brief.env.map.parent")}
                    </span>
                    <button
                      type="button"
                      data-brief-catalog-parent-link={selectedParent.id}
                      onClick={() => revealNode(selectedParent.id)}
                      className="flex w-full items-center gap-1.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-left text-xs text-primary hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                    >
                      <Badge variant="outline" className="font-mono uppercase">
                        {selectedParent.kind}
                      </Badge>
                      <span className="min-w-0 truncate">{selectedParent.title}</span>
                    </button>
                  </div>
                ) : null}

                {selectedChildren.length > 0 ? (
                  <div className="space-y-1">
                    <span className="block text-[11px] font-medium text-secondary">
                      {t("brief.env.map.children")}
                    </span>
                    <div className="flex flex-wrap gap-1">
                      {selectedChildren.map((child) => (
                        <button
                          key={child.id}
                          type="button"
                          data-brief-catalog-child-link={child.id}
                          onClick={() => revealNode(child.id)}
                          className="inline-flex max-w-full items-center gap-1 rounded-sm border border-subtle bg-panel-raised px-1.5 py-1 text-left text-[11px] text-primary hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                        >
                          <Badge variant="outline" className="font-mono text-[9px] uppercase">
                            {child.kind}
                          </Badge>
                          <span className="min-w-0 max-w-48 truncate">{child.title}</span>
                        </button>
                      ))}
                    </div>
                  </div>
                ) : null}

                {related && related.outgoing.length > 0 ? (
                  <div className="space-y-1" data-brief-catalog-outgoing="true">
                    <span className="block text-[11px] font-medium text-secondary">
                      {t("brief.env.map.outgoing")}
                    </span>
                    <div className="flex flex-wrap gap-1">
                      {related.outgoing.map(({ edge, node: target }) => (
                        <button
                          key={edge.id}
                          type="button"
                          data-brief-catalog-outgoing-link={target.id}
                          data-brief-catalog-edge={edge.id}
                          onClick={() => revealNode(target.id)}
                          title={edge.label ?? edge.kind ?? undefined}
                          className="inline-flex max-w-full items-center gap-1 rounded-sm border border-subtle bg-panel-raised px-1.5 py-1 text-left text-[11px] text-primary hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                        >
                          <Badge variant="info" className="text-[9px]">
                            {edge.kind ?? "link"}
                          </Badge>
                          <span className="min-w-0 max-w-40 truncate">{target.title}</span>
                        </button>
                      ))}
                    </div>
                  </div>
                ) : null}

                {related && related.incoming.length > 0 ? (
                  <div className="space-y-1" data-brief-catalog-incoming="true">
                    <span className="block text-[11px] font-medium text-secondary">
                      {t("brief.env.map.incoming")}
                    </span>
                    <div className="flex flex-wrap gap-1">
                      {related.incoming.map(({ edge, node: source }) => (
                        <button
                          key={edge.id}
                          type="button"
                          data-brief-catalog-incoming-link={source.id}
                          data-brief-catalog-edge={edge.id}
                          onClick={() => revealNode(source.id)}
                          title={edge.label ?? edge.kind ?? undefined}
                          className="inline-flex max-w-full items-center gap-1 rounded-sm border border-subtle bg-panel-raised px-1.5 py-1 text-left text-[11px] text-primary hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                        >
                          <Badge variant="outline" className="text-[9px]">
                            {edge.kind ?? "link"}
                          </Badge>
                          <span className="min-w-0 max-w-40 truncate">{source.title}</span>
                        </button>
                      ))}
                    </div>
                  </div>
                ) : null}

                <div className="space-y-1">
                  <span className="block text-[11px] font-medium text-secondary">
                    {t("brief.env.prototype.sourceRefs")}
                  </span>
                  {(selectedNode.source_refs?.length ?? 0) === 0 ? (
                    <p className="text-[11px] text-muted">{t("brief.env.map.noSources")}</p>
                  ) : (
                    <ul className="space-y-1" data-brief-catalog-sources="true">
                      {(selectedNode.source_refs ?? []).map((ref, refIndex) => {
                        const safeUrl = safeHttpUrl(ref.url);
                        return (
                          <li
                            key={`${ref.kind}-${refIndex}`}
                            data-brief-catalog-source-item={refIndex}
                            className="flex flex-wrap items-center gap-1 text-[11px] text-secondary"
                          >
                            <Badge variant="outline" className="text-[9px]">
                              {ref.kind}
                            </Badge>
                            {safeUrl ? (
                              <a
                                href={safeUrl}
                                target="_blank"
                                rel="noopener noreferrer"
                                title={safeUrl}
                                data-brief-catalog-source-link="true"
                                className="min-w-0 max-w-full truncate text-link underline-offset-2 hover:underline"
                              >
                                {ref.label || safeUrl}
                              </a>
                            ) : (
                              <span className="min-w-0 max-w-full truncate text-primary">
                                {ref.label}
                              </span>
                            )}
                            {ref.url && !safeUrl ? (
                              <span className="min-w-0 max-w-full truncate font-mono text-[10px] text-muted">
                                {ref.url}
                              </span>
                            ) : null}
                            {ref.path ? (
                              <span className="min-w-0 max-w-full truncate font-mono text-[10px] text-muted">
                                {ref.path}
                              </span>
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

                <div className="space-y-1" data-brief-catalog-mockup="true">
                  <span className="block text-[11px] font-medium text-secondary">
                    {t("brief.env.mockup.title")}
                  </span>
                  <BriefMockupPreview
                    screen={selectedScreen}
                    node={selectedNode}
                    appName={mockupAppName}
                    t={t}
                    frameClassName="h-[220px]"
                  />
                </div>
              </div>
            )}
          </PanelBody>
        </Panel>
      </div>
    </div>
  );
}

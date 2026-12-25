import * as React from "react";
import { invoke } from "@tauri-apps/api/core";
import { Background, Controls, MarkerType, MiniMap, ReactFlow } from "@xyflow/react";
import { ArrowLeft, ArrowRight, ChevronRight, GitBranch, List, Image, Code2 } from "lucide-react";
import { Button, Input, Textarea, cn } from "@atrium/ui";
import {
  FLOWMAP_EDGE_TYPES,
  FLOWMAP_NODE_TYPES,
  flowMapMiniMapNodeColor,
  type FlowMapEdgeType,
  type FlowMapNodeType,
} from "./flowmapGraph";
import { FLOWMAP_NODE_HEIGHT, FLOWMAP_NODE_WIDTH, layoutFlowGraph } from "./flowmapLayout";
import { ancestorsOf, buildSpecIndex, childrenOf, searchSpecNodes } from "./spec";
import { journeyGraph, type JourneyMode } from "./journeyGraph";
import { useMapSearch } from "./mapSearch";
import { readOriginals } from "./journeyImport";
import { JourneyDesign } from "./JourneyDesign";
import type { WorkspaceSectionProps } from "./workspace";
import type { BriefApi, BriefSpecNode } from "./types";

interface Props extends WorkspaceSectionProps {
  api?: BriefApi;
  projectId: string;
  briefId: string;
  originals?: Map<string, string>;
  setOriginals: (images: Map<string, string>) => void;
}

function originalBytes(url: string) {
  const prefix = /^data:(image\/(?:png|jpeg));base64,/.exec(url);
  if (!prefix) throw new Error("Unsupported local image");
  const binary = atob(url.slice(prefix[0].length));
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < bytes.length; i++) bytes[i] = binary.charCodeAt(i);
  return {bytes, type: prefix[1]};
}

async function matchesOriginal(url: string, expected: string | undefined) {
  if (!expected || !/^sha256:[a-f0-9]{64}$/.test(expected)) return false;
  const hash = await crypto.subtle.digest("SHA-256", originalBytes(url).bytes);
  const hex = Array.from(new Uint8Array(hash), byte => byte.toString(16).padStart(2, "0")).join("");
  return `sha256:${hex}` === expected;
}

export function BriefJourneys(props: Props) {
  const { workspace, onChange, t, selectedNodeId, onSelectNode, disabled, originals, setOriginals } = props;
  const index = React.useMemo(
    () => props.mapIndex ?? buildSpecIndex(workspace),
    [props.mapIndex, workspace.spec_nodes, workspace.spec_edges, workspace.screens, workspace.overview?.sources],
  );
  const journeys = React.useMemo(() => index.nodes.filter(n => n.kind === "journey"), [index]);
  const apps = React.useMemo(() => index.nodes.filter(n => n.kind === "portfolio" || n.kind === "app"), [index]);
  const portfolio = apps.find(n => n.kind === "portfolio");
  const firstPath = journeys[0]?.main;
  const selected =
    index.byId.get(selectedNodeId ?? "") ?? portfolio ??
    (Array.isArray(firstPath) ? index.byId.get(firstPath[0] ?? "") : undefined) ?? index.nodes[0];
  const [mode, setMode] = React.useState<JourneyMode>(() => {
    const journey = index.byId.get(selected?.parent_id ?? "");
    return selected && journey?.kind === "journey" && Array.isArray(journey.main) && journey.main.includes(selected.id)
      ? "path" : "focus";
  });
  const [view, setView] = React.useState<"graph" | "image" | "html">("image");
  const [panel, setPanel] = React.useState("actions");
  const [query, setQuery] = React.useState("");
  const [hidden, setHidden] = React.useState(false);
  const searching = !!query.trim() && !hidden;
  const navigation = useMapSearch(searching, open => setHidden(!open));
  const heading = React.useRef<HTMLHeadingElement>(null);
  const focusDetail = React.useRef(false);
  React.useLayoutEffect(() => {
    if (focusDetail.current) heading.current?.focus();
    focusDetail.current = false;
  });
  const [history, setHistory] = React.useState<{ id: string; frame: number; panel: string }[]>([]);
  const [fileError, setFileError] = React.useState(false);
  const [limit, setLimit] = React.useState(30);
  const results = React.useMemo(() => (query.trim() ? searchSpecNodes(index, query) : []), [index, query]);
  const graph = React.useMemo(() => {
    if (!selected) return;
    if (view === "graph") return journeyGraph(index, selected, mode);
    const journey = ancestorsOf(index, selected.id).find((n) => n.kind === "journey");
    return { journey, path: Array.isArray(journey?.main) ? journey.main : [], nodes: [], edges: [] };
  }, [index, selected, mode, view]);
  const layout = React.useMemo(
    () =>
      view === "graph" && graph
        ? layoutFlowGraph(
            graph.nodes,
            graph.edges.map((e) => ({ source: e.from, target: e.to })),
            "TB",
          )
        : null,
    [graph, view],
  );
  const parent = index.byId.get(selected?.parent_id ?? "");
  const source =
    index.byId.get(selected?.reference ?? "") ??
    (selected?.kind === "action" && parent?.kind === "screen" ? parent : selected);
  const frames = Array.isArray(source?.frames) ? source.frames : [];
  const frame = (selectedNodeId === selected?.id ? props.selectedFrame : undefined) ?? selected?.frame ?? 0;
  const picture = frames[frame];
  const key = picture && workspace.journey_images?.[picture.image];
  const preview = picture && workspace.journey_previews?.[picture.image];
  const { projectId, briefId, api } = props;
  const attachment = picture && workspace.journey_original_ids?.[picture.image];
  const remoteId = typeof attachment === "string" &&
    /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i.test(attachment) ? attachment : undefined;
  const expected = picture && workspace.journey_original_sha256?.[picture.image];
  const attached = key && originals?.get(key);
  const local = !remoteId && attached;
  const request = React.useMemo(() =>
    !local && key && preview && projectId && briefId && view !== "graph"
      ? {projectId, briefId, imageKey:key, preview, remoteId, expected, attached} : null,
    [local, key, preview, projectId, briefId, remoteId, expected, attached, view === "graph"]);
  const [loaded, setLoaded] = React.useState<{ request: typeof request; url: string }>();
  React.useEffect(() => {
    if (!request) return;
    let active = true;
    const { remoteId: id, expected: hash, attached: html, ...cacheKey } = request;
    void (async () => {
      if (id && api?.loadBriefImageAsset) {
        try {
          const url = await api.loadBriefImageAsset(projectId, briefId, id, "content");
          if (active) setLoaded({request,url});
          return;
        } catch (error) {
          // A denied or deleted asset must not be resurrected from a local cache.
          const status = (error as {status?:number} | null)?.status;
          if (status && status >= 400 && status < 500) return;
        }
      }
      if (active && id && html && await matchesOriginal(html, hash)) {
        if (active) setLoaded({request,url:html});
        return;
      }
      if (active && "__TAURI_INTERNALS__" in window) {
        const url = await invoke<string | null>("brief_original", cacheKey);
        if (url && (!id || await matchesOriginal(url, hash)) && active) setLoaded({request,url});
      }
    })().catch(() => { /* Local cache unavailable. */ });
    return () => { active = false; };
  }, [request, api, projectId, briefId]);
  const original = local || (request && loaded?.request === request ? loaded.url : undefined);
  const [sharing, setSharing] = React.useState(false);
  const [shareError, setShareError] = React.useState(false);
  const current = React.useRef<Props | undefined>(props);
  React.useLayoutEffect(() => {
    current.current = props;
    return () => { current.current = undefined; };
  }, [props]);
  async function share() {
    if (!picture || !original || !api?.importBriefImage || disabled || sharing || remoteId) return;
    setSharing(true);
    setShareError(false);
    try {
      const {bytes, type} = originalBytes(original);
      const file = new Blob([bytes], {type});
      const { image } = await api.importBriefImage(projectId, briefId, {
        file, filename: type === "image/png" ? "original.png" : "original.jpg",
      });
      const latest = current.current;
      if (!latest || latest.disabled || latest.projectId !== projectId || latest.briefId !== briefId ||
          latest.workspace.journey_images?.[picture.image] !== key ||
          latest.workspace.journey_previews?.[picture.image] !== preview || !image.available ||
          image.project_id !== projectId || image.brief_id !== briefId) throw new Error("Attachment unavailable");
      latest.onChange({
        ...latest.workspace,
        journey_original_ids: {...latest.workspace.journey_original_ids, [picture.image]:image.id},
        journey_original_sha256: {...latest.workspace.journey_original_sha256, [picture.image]:image.sha256},
      });
    } catch { setShareError(true); }
    finally { setSharing(false); }
  }
  const image = original || (preview ? `data:image/webp;base64,${preview}` : undefined);
  const [dimensions, setDimensions] = React.useState<{url:string;width:number;height:number}>();
  const size = dimensions?.url === image ? dimensions : undefined;
  const [actual, setActual] = React.useState(false);
  React.useEffect(() => { setActual(false); }, [image]);
  const alternatives = React.useMemo(() => {
    if (!graph?.journey) return [];
    const path = new Set(graph.path);
    return childrenOf(index, graph.journey.id).filter(n => !path.has(n.id));
  }, [index, graph?.journey, graph?.path]);
  const alternativeOptions = React.useMemo(() => alternatives.map(n => (
    <option key={n.id} value={n.id}>{n.title}</option>
  )), [alternatives]);
  if (!selected || !graph || !source) return <p>{t("brief.env.map.noResults")}</p>;
  const steps = childrenOf(index, source.id);
  const outgoing = index.outgoing.get(selected.id) ?? [];
  const incoming = index.incoming.get(selected.id) ?? [];
  const controller = selected.kind === "api" ? selected.route?.match(/^\/api\/([^/]+)/i)?.[1] : undefined;
  const entities = controller
    ? workspace.data_models?.flatMap(
        (model) => model.entities?.filter((e) => e.name.toLowerCase() === controller.toLowerCase()) ?? [],
      )
    : [];
  const route =
    source.kind === "route"
      ? source
      : (index.outgoing.get(source.id) ?? [])
          .map((e) => index.byId.get(e.to))
          .find((n) => n?.kind === "route");
  const go = (id: string, f?: number, back = false) => {
    const next = index.byId.get(id);
    if (!next) return;
    if (searching || back) focusDetail.current = true;
    const target = next.kind === "journey" && Array.isArray(next.main) ? (next.main[0] ?? id) : id;
    if (!back && selected.id !== target)
      setHistory((h) => [...h.slice(-49), { id: selected.id, frame, panel }]);
    setPanel("actions");
    if (next.kind === "journey") setMode("path");
    else if (!graph.journey || next.parent_id !== graph.journey.id) setMode("focus");
    else if (mode === "path" && !graph.path.includes(id)) setMode("all");
    setQuery("");
    setLimit(30);
    if (view !== "graph" || next.kind === "journey") setView("image");
    onSelectNode?.(target, f);
  };
  const nodes: FlowMapNodeType[] = layout
    ? graph.nodes.map((n) => {
        const count = childrenOf(index, n.id).length;
        const external = !!n.app_key && !!selected.app_key && n.app_key !== selected.app_key;
        const order = graph.path.indexOf(n.id);
        return {
          id: n.id,
          type: "briefMapNode",
          position: layout.positions.get(n.id)!,
          width: FLOWMAP_NODE_WIDTH,
          height: FLOWMAP_NODE_HEIGHT,
          style: { width: FLOWMAP_NODE_WIDTH, height: FLOWMAP_NODE_HEIGHT },
          selected: n.id === selected.id,
          ariaLabel: n.title,
          data: {
            nodeId: n.id,
            title: n.title,
            kind: n.kind,
            kindLabel: order >= 0 ? `${order + 1} · ${n.kind}` : n.kind,
            childCount: count,
            childCountLabel: t("brief.env.map.childCount", { count }),
            appLabel: n.app_key,
            statusLabel: n.trigger,
            role: external ? "external" : n.id === selected.id ? "focus" : "child",
            selected: n.id === selected.id,
            externalLabel: n.app_key ?? "",
            ariaLabel: n.title,
            drillLabel: t("brief.env.map.drillDown"),
            onDrill: go,
          },
        };
      })
    : [];
  const edges: FlowMapEdgeType[] = layout
    ? graph.edges.map((e) => {
        const cross =
          e.kind === "cross_app" || index.byId.get(e.from)?.app_key !== index.byId.get(e.to)?.app_key;
        const hit = e.from === selected.id || e.to === selected.id;
        return {
          id: e.id,
          type: "briefMapEdge",
          source: e.from,
          target: e.to,
          markerEnd: { type: MarkerType.ArrowClosed, color: "var(--atrium-text-muted)" },
          data: {
            kind: e.kind ?? "",
            highlighted: hit || e.kind === "navigation",
            external: cross,
            label: hit || mode === "path" ? e.label : undefined,
          },
        };
      })
    : [];
  const cardNote = (node: BriefSpecNode) => {
    if (node.kind === "journey") return node.summary;
    if (node.kind !== "app") return;
    const children = childrenOf(index, node.id);
    const scenarios = children.filter(child => child.kind === "journey").length;
    const modules = children.filter(child => child.kind === "module").length;
    return `${t("brief.journey.title")}: ${scenarios} · ${t("brief.journey.modules")}: ${modules}`;
  };
  const row = (n: BriefSpecNode, label?: string, note?: string, f?: number, unique = n.id) => (
    <button
      key={unique}
      type="button"
      className={cn(
        "group flex w-full min-w-0 items-center gap-3 rounded-md border p-3 text-left text-sm hover:border-brand hover:bg-hover",
        n.id === selected.id ? "border-brand bg-selected" : "border-subtle bg-panel",
      )}
      onClick={() => go(n.id, f)}
    >
      <span className="min-w-0 flex-1 break-words">
        <span className="block font-medium">{label || n.title}</span>
        {label && (
          <span className="mt-1 flex items-center gap-1 text-xs text-brand">
            <ArrowRight className="size-3 shrink-0" />
            {n.app_key && n.app_key !== selected.app_key ? `${n.app_key} · ` : ""}
            {n.title}
          </span>
        )}
        {note && <span className="mt-1 block text-xs leading-5 text-secondary">{note}</span>}
      </span>
      <ChevronRight className="size-4 shrink-0 text-muted group-hover:text-brand" />
    </button>
  );
  const modes = ["focus", "path", "all"] as const;
  const canDesign = ["screen", "action", "state"].includes(selected.kind) || !!selected.screen_id;
  const groups = [
    { label: t("brief.env.overview.apps"), items: steps.filter((n) => n.kind === "app") },
    { label: t("brief.journey.title"), items: steps.filter((n) => n.kind === "journey") },
    { label: t("brief.journey.modules"), items: steps.filter((n) => n.kind === "module") },
    { label: t("brief.journey.links"), items: steps.filter((n) => n.kind === "integration") },
    {
      label: t("brief.env.map.childCount", { count: steps.length }),
      items: steps.filter((n) => !["app", "journey", "module", "integration"].includes(n.kind)),
    },
  ].filter((g) => g.items.length);
  const calls = route ? (index.outgoing.get(route.id) ?? []) : [];
  const actions = outgoing.filter((e) => e.kind === "navigation" || e.kind === "branches_to");
  const related = outgoing.filter((e) => !actions.includes(e) && e.to !== route?.id);
  const panels = [
    { id: "actions", label: t("brief.journey.actions") },
    ...(canDesign && steps.length && actions.length
      ? [{ id: "steps", label: `${t("brief.journey.steps")} · ${steps.length}` }]
      : []),
    ...(source.rules || source.fields || source.actor || source.questions
      ? [{ id: "rules", label: t("brief.journey.rules") }]
      : []),
    ...(route ? [{ id: "api", label: `API · ${route.title}` }] : []),
    ...(source.source_refs?.length ||
    (source.detail && (source !== selected || selected.kind === "screen" || selected.summary))
      ? [{ id: "source", label: t("brief.journey.source") }]
      : []),
    { id: "review", label: t("brief.journey.reviewTab") },
  ];
  const renderLinks = (links: typeof outgoing, reverse = false) =>
    links.map((e) => {
      const n = index.byId.get(reverse ? e.from : e.to);
      return n && row(n, e.label, e.note, reverse ? undefined : e.frame, e.id);
    });
  const showMedia = view === "graph" || (view === "html" && canDesign) || !!image;
  return (
    <section className="flex h-full min-h-[480px] min-w-0 flex-col gap-2 text-xs" data-journeys>
      <div className="relative flex flex-wrap items-center gap-1.5">
        <Button
          size="xs"
          variant="secondary"
          disabled={!history.length}
          aria-label={t("brief.journey.history")}
          onClick={() => {
            const last = history.at(-1)!;
            go(last.id, last.frame, true);
            setPanel(last.panel);
            setHistory((h) => h.slice(0, -1));
          }}
        >
          <ArrowLeft className="size-4" />
        </Button>
        {portfolio && selected !== portfolio && (
          <Button size="sm" variant="secondary" onClick={() => { go(portfolio.id); setView("image"); }}>
            {t("brief.appsHome")}
          </Button>
        )}
        <select
          aria-label={t("brief.journey.title")}
          className="max-w-64 rounded-sm border border-subtle bg-panel p-1.5"
          value={graph.journey?.id ?? ""}
          onChange={(e) => go(e.target.value)}
        >
          <option value="" disabled>
            {t("brief.journey.title")}
          </option>
          {journeys.map((n) => (
            <option key={n.id} value={n.id}>
              {n.app_key} · {n.title}
            </option>
          ))}
        </select>
        <select
          aria-label={t("brief.env.overview.apps")}
          className="max-w-44 rounded-sm border border-subtle bg-panel p-1.5"
          value=""
          onChange={(e) => go(e.target.value)}
        >
          <option value="" disabled>
            {t("brief.env.overview.apps")}
          </option>
          {apps.map((n) => (
            <option key={n.id} value={n.id}>
              {n.title}
            </option>
          ))}
        </select>
        <div className="relative min-w-44 flex-1" onKeyDown={navigation.onKeyDown}>
          <Input
            ref={navigation.search}
            type="search"
            aria-label={t("brief.env.map.search")}
            value={query}
            placeholder={t("brief.env.map.searchPlaceholder")}
            onChange={(e) => {
              setHidden(false);
              setQuery(e.target.value);
              setLimit(30);
            }}
          />
          {searching && (
            <div
              ref={el => { navigation.results.current = el; }}
              role="region"
              aria-label={t("brief.env.map.searchResults")}
              className="absolute inset-x-0 top-full z-30 max-h-[45vh] space-y-1 overflow-auto bg-panel p-2 shadow-lg">
              {results.slice(0, limit).map((n) => row(n))}
              {!results.length && t("brief.env.map.noResults")}
              {results.length > limit && (
                <Button size="xs" onClick={() => setLimit(limit + 30)}>
                  {t("brief.journey.more")}
                </Button>
              )}
            </div>
          )}
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-1">
        {ancestorsOf(index, selected.id).map((n) => (
          <button
            key={n.id}
            type="button"
            className="flex max-w-48 items-center text-secondary hover:text-brand"
            onClick={() => go(n.id)}
          >
            <ChevronRight className="size-3 shrink-0" />
            <span className="truncate">{n.title}</span>
          </button>
        ))}
      </div>
      <div className="flex flex-wrap items-center gap-1">
        {(image || view !== "image") && (
          <Button
            size="sm"
            variant={view === "image" ? "primary" : "secondary"}
            onClick={() => setView("image")}
          >
            {image ? <Image className="size-4" /> : <List className="size-4" />}
            {t(
              image
                ? original
                  ? "brief.journey.original"
                  : "brief.journey.preview"
                : "brief.journey.detail",
            )}
          </Button>
        )}
        {props.designAction?.(selected.id, frames.length ? `journeys:${frame}` : "journeys")}
        {canDesign && (
          <Button
            size="sm"
            variant={view === "html" ? "primary" : "secondary"}
            onClick={() => setView("html")}
          >
            <Code2 className="size-4" />
            {t("brief.journey.html")}
          </Button>
        )}
        {frames.length > 1 && (
          <select
            className="min-w-0 max-w-80 rounded-md border border-subtle bg-panel p-2"
            aria-label={t("brief.journey.frames")}
            value={frame}
            onChange={(e) => onSelectNode?.(selected.id, +e.target.value)}
          >
            {frames.map((x, j) => (
              <option key={j} value={j}>
                {j + 1}/{frames.length} · {x.label}
              </option>
            ))}
          </select>
        )}
        <Button
          className="ml-auto"
          size="sm"
          variant={view === "graph" ? "primary" : "ghost"}
          onClick={() => setView("graph")}
        >
          <GitBranch className="size-4" />
          {t("brief.journey.graph")}
        </Button>
      </div>
      {view !== "graph" && graph.path.length > 0 && (
        <nav
          aria-label={t("brief.journey.path")}
          className="flex max-h-32 shrink-0 flex-wrap gap-1 overflow-auto rounded-md border border-subtle bg-panel p-2"
        >
          {graph.path.map((id, i) => (
            <button
              type="button"
              key={id}
              aria-current={id === selected.id ? "step" : undefined}
              className={cn(
                "rounded-md px-2.5 py-2 text-left text-[13px] hover:bg-hover",
                id === selected.id
                  ? "bg-selected font-semibold text-brand ring-1 ring-inset ring-brand"
                  : "text-secondary",
              )}
              onClick={() => go(id)}
            >
              {i + 1}. {index.byId.get(id)?.title}
            </button>
          ))}
          {alternatives.length > 0 && (
            <select
              className="ml-auto max-w-56 rounded-md border border-subtle bg-panel px-2 py-1"
              aria-label={t("brief.journey.alternatives")}
              value={alternatives.some((n) => n.id === selected.id) ? selected.id : ""}
              onChange={(e) => go(e.target.value)}
            >
              <option value="" disabled>
                {t("brief.journey.alternatives")} · {alternatives.length}
              </option>
              {alternativeOptions}
            </select>
          )}
        </nav>
      )}
      <div
        className={cn(
          "grid min-h-52 flex-1 gap-3",
          showMedia ? "grid-cols-1 grid-rows-[minmax(260px,1fr)_minmax(300px,1fr)] overflow-auto lg:grid-cols-[minmax(0,1fr)_minmax(340px,44%)] lg:grid-rows-1" : "grid-cols-1",
        )}
      >
        {showMedia && (
          <div className="flex min-h-0 min-w-0 flex-col gap-2">
            {view === "graph" && (
              <div className="flex flex-wrap gap-1">
                {modes.map((m) => (
                  <Button
                    key={m}
                    size="xs"
                    variant={mode === m && view === "graph" ? "primary" : "secondary"}
                    disabled={m !== "focus" && !graph.journey}
                    onClick={() => {
                      if (m === "path" && !graph.path.includes(selected.id) && graph.path[0])
                        go(graph.path[0]);
                      setMode(m);
                      setView("graph");
                    }}
                  >
                    {t(`brief.journey.${m}`)}
                  </Button>
                ))}
              </div>
            )}
            {view === "html" && canDesign ? (
              <JourneyDesign
                {...props}
                node={source}
                frame={frame}
                image={image}
                actions={outgoing
                  .filter((e) => e.kind === "branches_to" || e.kind === "navigation")
                  .map((e) => e.label ?? "")
                  .filter(Boolean)}
              />
            ) : view === "image" && image ? (
              <div
                key={`${selected.id}:${frame}`}
                className="min-h-0 flex-1 overflow-auto rounded-md border border-subtle bg-panel"
              >
                <div className="sticky left-0 top-0 z-10 flex flex-wrap items-center gap-2 border-b border-subtle bg-panel px-3 py-2 text-sm">
                  <span className="min-w-0 flex-1 break-words font-medium">{picture?.label}</span>
                  {remoteId && original && <span className="text-xs text-secondary">{t("brief.journey.shared")}</span>}
                  {!remoteId && original && api?.importBriefImage && !disabled && <>
                    <span className="text-xs text-secondary">{t("brief.journey.shareHint")}</span>
                    <Button size="sm" variant="secondary" disabled={sharing} onClick={() => void share()}>
                      {t("brief.journey.share")}
                    </Button>
                  </>}
                  {shareError && <span role="alert">{t("brief.journey.shareFailed")}</span>}
                  {!original && <span className="text-xs text-warning">{t("brief.journey.lowRes")}</span>}
                  {size && <span className="text-xs text-secondary">{size.width} × {size.height} px</span>}
                  {original && size && <Button size="sm" variant="secondary" onClick={() => setActual(!actual)}>
                    {actual ? t("brief.journey.fit") : "1:1"}
                  </Button>}
                </div>
                <div className="relative mx-auto" style={{width:size?.width ?? "fit-content",maxWidth:actual ? "none" : "100%"}}>
                  <img key={image} className="block w-full" src={image} alt={picture?.label}
                    onLoad={({currentTarget:img}) => setDimensions({url:image,width:img.naturalWidth,height:img.naturalHeight})}
                    onError={() => { if (request && original) setLoaded(undefined); }} />
                  {frame === selected.frame &&
                    outgoing.map(
                      (e) =>
                        e.spot && (
                          <button
                            key={e.id}
                            type="button"
                            className="absolute rounded-sm border border-brand hover:bg-selected focus:ring-2 focus:ring-focus-ring"
                            aria-label={e.label}
                            title={e.label}
                            onClick={() => go(e.to, e.frame)}
                            style={{
                              left: `${e.spot[0]}%`,
                              top: `${e.spot[1]}%`,
                              width: `${e.spot[2]}%`,
                              height: `${e.spot[3]}%`,
                            }}
                          />
                        ),
                    )}
                </div>
              </div>
            ) : (
              <div
                className="min-h-0 flex-1 rounded-md border border-subtle bg-canvas"
                onKeyDownCapture={event => {
                  if (event.key !== "Enter" && event.key !== " ") return;
                  const target = event.target as Element;
                  if (!target.matches(".react-flow__node")) return;
                  const id = target.getAttribute("data-id");
                  if (!id || !index.byId.has(id)) return;
                  event.preventDefault();
                  event.stopPropagation();
                  focusDetail.current = true;
                  go(id);
                }}
              >
                <ReactFlow
                  key={`${mode}:${graph.nodes[0]?.id}`}
                  nodes={nodes}
                  edges={edges}
                  nodeTypes={FLOWMAP_NODE_TYPES}
                  edgeTypes={FLOWMAP_EDGE_TYPES}
                  fitView
                  fitViewOptions={{ padding: 0.13, maxZoom: 1 }}
                  minZoom={0.08}
                  maxZoom={2}
                  nodesDraggable={false}
                  nodesConnectable={false}
                  zoomOnDoubleClick={false}
                  onNodeClick={(_, n) => go(n.id)}
                  onEdgeClick={(_, e) => go(e.target, index.edges.find((x) => x.id === e.id)?.frame)}
                  aria-label={t("brief.journey.title")}
                >
                  <Background gap={20} color="var(--atrium-border-subtle)" />
                  <Controls showInteractive={false} />
                  <MiniMap
                    pannable
                    zoomable
                    nodeColor={flowMapMiniMapNodeColor}
                    maskColor="var(--atrium-bg-canvas)"
                    style={{ width: 120, height: 76, backgroundColor: "var(--atrium-bg-panel)" }}
                  />
                </ReactFlow>
              </div>
            )}
            {image && !original && (!originals || remoteId) && (
              <details className="rounded-md border border-subtle bg-panel p-2 text-secondary">
                <summary className="cursor-pointer">{t("brief.journey.attach")}</summary>
                <label className="block p-2">
                  {t("brief.journey.attach")}
                  <input
                    type="file"
                    accept=".html"
                    className="block w-full"
                    onChange={async (e) => {
                      const file = e.target.files?.[0];
                      if (!file) return;
                      e.target.value = "";
                      try {
                        const images = await readOriginals(file, workspace.journey_images!);
                        if (remoteId && (!key || !await matchesOriginal(images.get(key) ?? "", expected))) {
                          throw new Error("Wrong original");
                        }
                        setOriginals(images);
                        setFileError(false);
                      } catch {
                        setFileError(true);
                      }
                    }}
                  />
                </label>
              </details>
            )}
            {fileError && <p role="alert">{t("brief.journey.invalid")}</p>}
          </div>
        )}
        <aside
          key={selected.id}
          className="min-h-0 min-w-0 space-y-4 overflow-auto break-words rounded-lg border border-subtle bg-panel p-5 text-sm leading-6"
        >
          <header className="space-y-2">
            {(selected.app_key || selected.trigger) && selected.kind !== "app" && (
              <p className="text-xs font-medium text-brand">
                {[selected.app_key, selected.trigger].filter(Boolean).join(" · ")}
              </p>
            )}
            <h3 ref={heading} tabIndex={-1} className="text-xl font-semibold leading-7">{selected.title}</h3>
            {selected.kind === "portfolio" && <p className="text-secondary">{t("brief.start")}</p>}
            {view !== "image" && image && (
              <button type="button" className="float-right mb-2 ml-3" onClick={() => setView("image")}>
                <img
                  alt={picture?.label}
                  src={image}
                  className="max-h-24 max-w-32 rounded border border-subtle object-contain"
                />
              </button>
            )}
            {selected.kind !== "api" && (
              <p className="max-w-prose whitespace-pre-line text-secondary">
                {selected.summary ?? (selected.kind !== "screen" ? selected.detail : undefined)}
              </p>
            )}
          </header>
          <div className="sticky -top-5 z-10 flex flex-wrap gap-1 border-b border-subtle bg-panel py-2">
            {panels.map((p) => (
              <Button
                key={p.id}
                size="sm"
                variant={panel === p.id ? "primary" : "ghost"}
                aria-pressed={panel === p.id}
                className="max-w-full truncate"
                onClick={(e) => {
                  setPanel(p.id);
                  e.currentTarget.closest("aside")!.scrollTop = 0;
                }}
              >
                {p.id === "actions" && !canDesign ? t("brief.journey.detail") : p.label}
              </Button>
            ))}
          </div>
          {panel === "actions" && (
            <>
              {selected.kind === "api" && (
                <pre className="whitespace-pre-wrap break-words rounded-md border border-subtle bg-canvas p-4 text-[13px] leading-6">
                  {selected.detail}
                </pre>
              )}
              {!canDesign && groups.length > 0 && (
                <div
                  className={cn(
                    "grid items-start gap-5",
                    !showMedia && groups.length === 2 && selected.kind !== "portfolio" && "xl:grid-cols-2",
                  )}
                >
                  {groups.map((g) => (
                    <section key={g.label} aria-label={g.label} className="min-w-0 space-y-2">
                      <h4 className="font-semibold">
                        {g.label} <span className="ml-1 text-xs text-muted">{g.items.length}</span>
                      </h4>
                      <div className={cn("grid gap-2", g.items[0]?.kind === "app"
                        ? "grid-cols-1 md:grid-cols-2 xl:grid-cols-4"
                        : "grid-cols-[repeat(auto-fit,minmax(min(100%,290px),1fr))]")}>
                        {g.items.map((n) => row(n, undefined, cardNote(n)))}
                      </div>
                    </section>
                  ))}
                </div>
              )}
              {actions.length > 0 && <div className="space-y-2">{renderLinks(actions)}</div>}
              {canDesign && !actions.length && steps.length > 0 && (
                <div className="space-y-2">{steps.map((n) => row(n))}</div>
              )}
              {entities?.map((entity) => (
                <details key={entity.id}>
                  <summary className="cursor-pointer">
                    {t("brief.journey.entity")} · {entity.name}
                  </summary>
                  {entity.columns?.map((column) => (
                    <p key={column.id}>
                      {column.primary_key ? "PK · " : ""}
                      {column.name}: {column.data_type}
                    </p>
                  ))}
                </details>
              ))}
              {related.length > 0 && (
                <section className="space-y-2">
                  <h4 className="font-semibold">{t("brief.env.map.outgoing")}</h4>
                  {renderLinks(related)}
                </section>
              )}
              {incoming.length > 0 && (
                <details open={selected.kind === "integration" || selected.kind === "api"}>
                  <summary className="cursor-pointer font-semibold">
                    {t("brief.env.map.incoming")} · {incoming.length}
                  </summary>
                  <div className="mt-2 space-y-2">{renderLinks(incoming, true)}</div>
                </details>
              )}
            </>
          )}
          {panel === "steps" && <div className="space-y-2">{steps.map((n) => row(n))}</div>}
          {panel === "api" && route && (
            <div className="space-y-2">
              <p className="my-2 text-muted">{t("brief.journey.evidence")}</p>
              {source !== route && row(route, undefined, route.detail)}
              {calls.length ? renderLinks(calls) : <p>{t("brief.journey.noCalls")}</p>}
            </div>
          )}
          {panel === "source" && (
            <div className="max-w-prose space-y-3">
              {source.source_refs?.map((ref, i) => (
                <p key={i} className="select-text text-xs text-muted">
                  {ref.label} · {ref.url ?? ref.path}
                </p>
              ))}
              <p className="whitespace-pre-line">{source.detail}</p>
            </div>
          )}
          {panel === "rules" && (
            <div className="max-w-prose space-y-4">
              {[source.actor, source.fields, source.rules].map(
                (text, i) =>
                  text && (
                    <p key={i} className="whitespace-pre-line">
                      {text}
                    </p>
                  ),
              )}
              {source.questions && (
                <>
                  <h4 className="font-semibold text-warning">{t("brief.env.overview.openQuestions")}</h4>
                  <p className="whitespace-pre-line">{source.questions}</p>
                </>
              )}
            </div>
          )}
          {panel === "review" && (
            <label className="block text-muted">
              {t("brief.journey.review")}
              <Textarea
                disabled={disabled}
                className="mt-1 text-xs"
                value={selected.review_note ?? ""}
                maxLength={4000}
                onChange={(e) =>
                  onChange({
                    ...workspace,
                    spec_nodes: workspace.spec_nodes?.map((n) =>
                      n.id === selected.id ? { ...n, review_note: e.target.value } : n,
                    ),
                  })
                }
              />
            </label>
          )}
        </aside>
      </div>
    </section>
  );
}

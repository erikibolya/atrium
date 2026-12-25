import * as React from "react";
import { ExternalLink } from "lucide-react";
import { Badge, Input, Panel, PanelBody, PanelHeader } from "@atrium/ui";

import type { BriefWorkspaceSourceRef } from "./types";
import { safeHttpUrl, type WorkspaceSectionProps } from "./workspace";

function sourceMatchesRef(
  source: BriefWorkspaceSourceRef,
  ref: BriefWorkspaceSourceRef,
): boolean {
  if (!source || !ref || source.kind !== ref.kind) return false;
  if (source.kind === "bookstack") {
    if (!source.url || !ref.url) return false;
    const prefix = source.url.replace(/\/$/, "");
    return ref.url === prefix || ref.url.startsWith(`${prefix}/`);
  }
  if (source.kind === "repository" && source.label.startsWith("Repo ActiJobs")) {
    return Boolean(ref.path) && ref.path !== "repo-scaffold.json";
  }
  const sourceKey = `${source.url ?? source.path ?? source.label}`;
  const refKey = `${ref.url ?? ref.path ?? ref.label}`;
  return sourceKey === refKey;
}

interface EndpointReference {
  method: string;
  path: string;
  scope: string;
  status: "implemented" | "planned";
}

interface ToolReference {
  name: string;
  scope: string;
  status: "implemented" | "planned";
}

const ENDPOINTS: EndpointReference[] = [
  {
    method: "GET",
    path: "/api/v1/projects/{project_id}/briefs",
    scope: "briefs:read",
    status: "implemented",
  },
  {
    method: "POST",
    path: "/api/v1/projects/{project_id}/briefs",
    scope: "briefs:write",
    status: "implemented",
  },
  {
    method: "GET",
    path: "/api/v1/projects/{project_id}/briefs/{brief_id}",
    scope: "briefs:read",
    status: "implemented",
  },
  {
    method: "PATCH",
    path: "/api/v1/projects/{project_id}/briefs/{brief_id}",
    scope: "briefs:write",
    status: "implemented",
  },
  {
    method: "PATCH",
    path: "/api/v1/projects/{project_id}/briefs/{brief_id}/workspace",
    scope: "briefs:write",
    status: "planned",
  },
  {
    method: "POST",
    path: "/api/v1/projects/{project_id}/briefs/generate",
    scope: "briefs:write",
    status: "planned",
  },
  {
    method: "POST",
    path: "/api/v1/projects/{project_id}/briefs/{brief_id}/analyze-repo",
    scope: "briefs:write",
    status: "planned",
  },
  {
    method: "POST",
    path: "/api/v1/projects/{project_id}/briefs/{brief_id}/plan/materialize-wave",
    scope: "briefs:write",
    status: "planned",
  },
];

const TOOLS: ToolReference[] = [
  {
    name: "atrium_brief_list",
    scope: "project:read, task:read",
    status: "implemented",
  },
  {
    name: "atrium_brief_get",
    scope: "project:read, task:read",
    status: "implemented",
  },
  {
    name: "atrium_brief_update_draft",
    scope: "task:write, brief:write",
    status: "implemented",
  },
];

export function BriefEnvironmentAgents({
  workspace,
  t,
}: WorkspaceSectionProps) {
  const [query, setQuery] = React.useState("");
  const sources = React.useMemo(
    () =>
      (Array.isArray(workspace.overview?.sources) ? workspace.overview.sources : []).filter(
        (source): source is BriefWorkspaceSourceRef =>
          Boolean(source && typeof source === "object" && typeof source.label === "string"),
      ),
    [workspace.overview?.sources],
  );
  const activity = Array.isArray(workspace.activity) ? workspace.activity : [];
  const usage = React.useMemo(() => {
    const nodesByIndex = new Map<number, number>();
    const screensByIndex = new Map<number, number>();
    const specs = Array.isArray(workspace.spec_nodes) ? workspace.spec_nodes : [];
    const screens = Array.isArray(workspace.screens) ? workspace.screens : [];
    sources.forEach((source, sourceIndex) => {
      let nodes = 0;
      for (const node of specs) {
        const refs = Array.isArray(node?.source_refs) ? node.source_refs : [];
        if (refs.some((ref) => sourceMatchesRef(source, ref as BriefWorkspaceSourceRef))) nodes += 1;
      }
      let linkedScreens = 0;
      for (const screen of screens) {
        const refs = Array.isArray(screen?.source_refs) ? screen.source_refs : [];
        if (refs.some((ref) => sourceMatchesRef(source, ref as BriefWorkspaceSourceRef))) {
          linkedScreens += 1;
        }
      }
      nodesByIndex.set(sourceIndex, nodes);
      screensByIndex.set(sourceIndex, linkedScreens);
    });
    return { nodesByIndex, screensByIndex };
  }, [sources, workspace.spec_nodes, workspace.screens]);
  const filteredSources = React.useMemo(() => {
    const tokens = query
      .trim()
      .toLocaleLowerCase("cs")
      .split(/\s+/)
      .filter(Boolean);
    if (tokens.length === 0) return sources.map((source, index) => ({ source, index }));
    return sources
      .map((source, index) => ({ source, index }))
      .filter(({ source }) => {
        const haystack = [source.kind, source.label, source.url, source.path, source.note]
          .filter(Boolean)
          .join(" ")
          .toLocaleLowerCase("cs");
        return tokens.every((token) => haystack.includes(token));
      });
  }, [sources, query]);

  return (
    <div className="space-y-3" data-brief-agents="true">
      <h2 className="text-sm font-semibold text-primary">{t("brief.env.agents.title")}</h2>

      <div className="grid gap-3 xl:grid-cols-2">
        <Panel bordered data-brief-agents-sources="true">
          <PanelHeader
            title={t("brief.env.agents.sources")}
            actions={<Badge variant="outline">{sources.length}</Badge>}
          />
          <PanelBody className="space-y-2 p-3">
            {sources.length === 0 ? (
              <p className="text-[11px] text-muted">{t("brief.env.overview.sourcesEmpty")}</p>
            ) : (
              <>
                <div className="flex flex-wrap items-center gap-2">
                  <Input
                    type="search"
                    inputSize="sm"
                    value={query}
                    aria-label={t("brief.env.agents.sourceFilter")}
                    placeholder={t("brief.env.agents.sourceFilter")}
                    data-brief-agent-source-search="true"
                    className="min-w-40 flex-1"
                    onChange={(event) => setQuery(event.target.value)}
                  />
                  <Badge variant="outline" data-brief-agent-source-count="true">
                    {t("brief.env.agents.sourceCount", {
                      shown: filteredSources.length,
                      total: sources.length,
                    })}
                  </Badge>
                </div>
                {filteredSources.length === 0 ? (
                  <p
                    data-brief-agent-source-empty="true"
                    className="text-[11px] text-muted"
                  >
                    {t("brief.env.agents.sourceNoMatch")}
                  </p>
                ) : (
              <ul role="list" className="space-y-1.5">
                {filteredSources.map(({ source, index }) => {
                  const href = safeHttpUrl(source.url);
                  const nodeCount = usage.nodesByIndex.get(index) ?? 0;
                  const screenCount = usage.screensByIndex.get(index) ?? 0;
                  return (
                    <li
                      key={`${source.kind}-${source.label}-${index}`}
                      data-brief-agent-source={source.kind}
                      data-brief-agent-source-nodes={nodeCount}
                      data-brief-agent-source-screens={screenCount}
                      className="rounded-sm border border-subtle bg-panel-raised px-2 py-1.5"
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <Badge variant="outline">{source.kind}</Badge>
                        {href ? (
                          <a
                            href={href}
                            target="_blank"
                            rel="noreferrer noopener"
                            className="inline-flex items-center gap-1 text-xs font-medium text-link underline-offset-2 hover:underline"
                          >
                            {source.label}
                            <ExternalLink className="size-3" aria-hidden="true" />
                          </a>
                        ) : (
                          <span className="text-xs font-medium text-primary">
                            {source.label}
                          </span>
                        )}
                      </div>
                      <p
                        className="mt-0.5 text-[10px] text-muted"
                        data-brief-agent-source-usage="true"
                      >
                        {t("brief.env.agents.sourceUsage", {
                          nodes: nodeCount,
                          screens: screenCount,
                        })}
                      </p>
                      {source.url && !href ? (
                        <p className="mt-0.5 break-all font-mono text-[10px] text-muted">
                          {source.url}
                        </p>
                      ) : null}
                      {source.note ? (
                        <p className="mt-0.5 text-[11px] leading-snug text-secondary">
                          {source.note}
                        </p>
                      ) : null}
                    </li>
                  );
                })}
              </ul>
                )}
              </>
            )}
          </PanelBody>
        </Panel>

        <Panel bordered data-brief-agents-activity="true">
          <PanelHeader
            title={t("brief.env.agents.activity")}
            actions={<Badge variant="outline">{activity.length}</Badge>}
          />
          <PanelBody className="space-y-2 p-3">
            {activity.length === 0 ? (
              <p className="text-[11px] text-muted">{t("brief.env.agents.activityEmpty")}</p>
            ) : (
              <ul role="list" className="space-y-1.5">
                {activity.map((entry) => (
                  <li
                    key={entry.id}
                    data-brief-activity-id={entry.id}
                    className="rounded-sm border border-subtle bg-panel-raised px-2 py-1.5"
                  >
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="text-xs font-medium text-primary">{entry.action}</span>
                      {entry.actor ? (
                        <Badge variant="outline">{entry.actor}</Badge>
                      ) : null}
                      {entry.at ? (
                        <span className="font-mono text-[10px] text-muted">{entry.at}</span>
                      ) : null}
                    </div>
                    {entry.detail ? (
                      <p className="mt-0.5 text-[11px] leading-snug text-secondary">
                        {entry.detail}
                      </p>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
          </PanelBody>
        </Panel>
      </div>

      <Panel bordered data-brief-agent-api="true">
        <PanelHeader title={t("brief.env.agents.api")} />
        <PanelBody className="space-y-3 p-3">
          <p
            role="note"
            className="rounded-sm border border-info-border bg-info-bg px-2 py-1.5 text-[11px] leading-snug text-info"
          >
            {t("brief.env.agents.apiNote")}
          </p>

          <section aria-label={t("brief.env.agents.tools")} className="space-y-1.5">
            <h3 className="text-[11px] font-semibold uppercase tracking-wide text-muted">
              {t("brief.env.agents.tools")}
            </h3>
            <ul role="list" className="space-y-1">
              {TOOLS.map((tool) => (
                <li
                  key={tool.name}
                  data-mcp-tool={tool.name}
                  className="flex flex-wrap items-center gap-2 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5"
                >
                  <code className="font-mono text-[11px] font-semibold text-primary">
                    {tool.name}
                  </code>
                  <Badge variant={tool.status === "implemented" ? "success" : "warning"}>
                    {tool.status === "implemented"
                      ? t("brief.env.agents.implemented")
                      : t("brief.env.agents.planned")}
                  </Badge>
                  <span className="ml-auto text-[10px] text-muted">
                    {t("brief.env.agents.scopes")}:{" "}
                    <span className="font-mono text-secondary">{tool.scope}</span>
                  </span>
                </li>
              ))}
            </ul>
          </section>

          <section aria-label={t("brief.env.agents.endpoints")} className="space-y-1.5">
            <h3 className="text-[11px] font-semibold uppercase tracking-wide text-muted">
              {t("brief.env.agents.endpoints")}
            </h3>
            <ul role="list" className="space-y-1">
              {ENDPOINTS.map((endpoint) => (
                <li
                  key={`${endpoint.method}-${endpoint.path}`}
                  data-api-endpoint={`${endpoint.method} ${endpoint.path}`}
                  className="flex flex-wrap items-center gap-2 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5"
                >
                  <Badge variant="outline" className="font-mono">
                    {endpoint.method}
                  </Badge>
                  <code className="min-w-0 break-all font-mono text-[10px] text-secondary">
                    {endpoint.path}
                  </code>
                  <Badge
                    variant={endpoint.status === "implemented" ? "success" : "warning"}
                    className="ml-auto"
                  >
                    {endpoint.status === "implemented"
                      ? t("brief.env.agents.implemented")
                      : t("brief.env.agents.planned")}
                  </Badge>
                  <span className="w-full text-[10px] text-muted">
                    {t("brief.env.agents.scopes")}:{" "}
                    <span className="font-mono text-secondary">{endpoint.scope}</span>
                  </span>
                </li>
              ))}
            </ul>
          </section>
        </PanelBody>
      </Panel>
    </div>
  );
}

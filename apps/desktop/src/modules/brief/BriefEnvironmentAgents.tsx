import * as React from "react";
import { ExternalLink } from "lucide-react";
import { Badge, Panel, PanelBody, PanelHeader } from "@atrium/ui";

import { safeHttpUrl, type WorkspaceSectionProps } from "./workspace";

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
  const sources = workspace.overview?.sources ?? [];
  const activity = workspace.activity ?? [];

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
              <ul role="list" className="space-y-1.5">
                {sources.map((source, index) => {
                  const href = safeHttpUrl(source.url);
                  return (
                    <li
                      key={`${source.kind}-${source.label}-${index}`}
                      data-brief-agent-source={source.kind}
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

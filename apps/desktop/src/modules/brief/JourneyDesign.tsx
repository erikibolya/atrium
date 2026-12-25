import * as React from "react";
import DOMPurify from "dompurify";
import { Button, Textarea } from "@atrium/ui";
import { buildPrototypeFrameUrl, prototypeHtmlBytes, PROTOTYPE_PREVIEW_MAX_BYTES, type WorkspaceSectionProps } from "./workspace";
import { renderWireframeHtml } from "./wireframe";
import type { BriefSpecNode } from "./types";

const policy = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'">`;
const valid = (html: string) => !!html.trim() && prototypeHtmlBytes(policy + html) <= PROTOTYPE_PREVIEW_MAX_BYTES;

function staticHtml(html: string) {
  return DOMPurify.sanitize(html, {
    WHOLE_DOCUMENT: true, USE_PROFILES: { html: true },
    FORBID_TAGS: ["meta", "base", "link", "iframe", "script", "object", "embed"],
    FORBID_ATTR: ["href", "srcset", "action", "formaction", "target", "ping"],
  });
}

function StaticFrame({ html, title }: { html: string; title: string }) {
  if (!valid(html)) return null;
  return <iframe title={title} sandbox="" referrerPolicy="no-referrer"
    src={buildPrototypeFrameUrl(policy + staticHtml(html))} className="h-full min-h-96 w-full border-0 bg-canvas" />;
}

interface DesignProps extends WorkspaceSectionProps {
  node: BriefSpecNode;
  frame: number;
  image?: string;
  actions: string[];
}

export function JourneyDesign({ node, frame, image, actions, workspace, onChange, t, disabled }: DesignProps) {
  const [compare, setCompare] = React.useState(false);
  const designs = workspace.journey_designs ?? [];
  const item = designs.find(d => d.node_id === node.id && d.frame === frame);
  const screen = workspace.screens?.find(s => s.id === node.screen_id);
  const html = item?.draft ?? item?.approved ?? node.frames?.[frame]?.html_template ?? node.html_template ?? staticHtml(renderWireframeHtml(screen ?? {
    id: node.id, app_key: node.app_key ?? "", route: node.route ?? "/", layout: "generic",
    title: node.frames?.[frame]?.label || node.title, summary: node.summary, actions,
    sections: [{ id: "content", kind: "content", title: node.title, text: node.summary, actions }],
  }));
  const cleaned = valid(html) ? staticHtml(html) : "";
  const update = (draft: string | undefined, approved = item?.approved) =>
    onChange({ ...workspace, journey_designs: [...designs.filter(d => d !== item),
      { node_id: node.id, frame, draft, approved }] });
  return <div className="flex h-full min-h-0 flex-col gap-2 overflow-auto">
    <div className="flex flex-wrap items-center gap-2">
      {image && <Button size="xs" variant="secondary" aria-pressed={compare} onClick={() => setCompare(!compare)}>
        {t("brief.journey.compare")}
      </Button>}
      <Button size="xs" disabled={disabled || !valid(cleaned) || item?.approved === cleaned}
        onClick={() => update(undefined, cleaned)}>{t("brief.journey.approve")}</Button>
      {item?.approved === cleaned && <span className="text-xs text-success">{t("brief.status.approved")}</span>}
      <span className="text-[11px] text-muted">{t("brief.journey.originalHint")}</span>
    </div>
    <div className="flex min-h-96 flex-1 gap-2">
      {compare && image && <div className="w-1/2 shrink-0 overflow-auto"><img className="mx-auto" src={image} alt={node.frames?.[frame]?.label ?? node.title} /></div>}
      {valid(html) ? <StaticFrame title={t("brief.journey.html")} html={html} /> :
        <p role="alert">{t("brief.env.prototype.tooLarge")}</p>}
    </div>
    <Textarea className="min-h-36 font-mono text-xs" aria-label={t("brief.env.prototype.htmlLabel")}
      disabled={disabled} value={html} onChange={event => update(event.target.value)} />
  </div>;
}

export function ApprovedScreens({ workspace, t, selectedNodeId, selectedFrame, onSelectNode }: WorkspaceSectionProps) {
  const designs = workspace.journey_designs?.filter(d => d.approved) ?? [];
  const selected = workspace.spec_nodes?.find(n => n.id === selectedNodeId);
  const choice = Math.max(0, designs.findIndex(d =>
    d.node_id === (selected?.reference ?? selectedNodeId) && d.frame === (selectedFrame ?? selected?.frame ?? 0)));
  const current = designs[choice];
  if (!current?.approved) return null;
  return <section className="mb-4 space-y-2" data-approved-screens>
    <h3 className="text-sm font-semibold">{t("brief.journey.approved")} · {designs.length}</h3>
    <select className="w-full bg-panel p-2 text-xs" aria-label={t("brief.journey.approved")} value={choice}
      onChange={e => {
        const design = designs[+e.target.value]!;
        onSelectNode?.(design.node_id, design.frame);
      }}>
      {designs.map((d,i) => {
        const node = workspace.spec_nodes?.find(n => n.id === d.node_id);
        return <option key={i} value={i}>{node?.app_key} / {node?.title} · {node?.frames?.[d.frame]?.label ?? d.frame+1}</option>;
      })}
    </select>
    <div className="h-[560px]"><StaticFrame html={current.approved} title={t("brief.journey.approved")} /></div>
  </section>;
}

import * as React from "react";
import { Button } from "@atrium/ui";
import { ImageIcon } from "lucide-react";
import type { BriefApi, BriefLinkView } from "../types";
import type { BriefMessageKey } from "../catalog";

interface Props {
  projectId: string;
  link: BriefLinkView;
  load: NonNullable<BriefApi["getLinkPreview"]>;
  open: boolean;
  toggle: () => void;
  refresh: () => void;
  t: (key: BriefMessageKey, params?: Record<string, string | number>) => string;
}

export function VisualPreview(props: Props) {
  const { open, toggle, t, link } = props;
  const id = React.useId();
  const action = t(open ? "brief.links.hide" : "brief.links.show");
  return (
    <div className="mt-1 min-w-0">
      <Button variant="ghost" size="xs" aria-expanded={open} aria-controls={id}
        className="h-auto min-h-6 max-w-full whitespace-normal [overflow-wrap:anywhere]"
        aria-label={`${action}: ${link.target_title ?? link.target_id}`} onClick={toggle}>
        <ImageIcon aria-hidden="true" size={14} />{action}
      </Button>
      <div id={id} role="status">{open && <PreviewBody {...props} />}</div>
    </div>
  );
}

function PreviewBody({ load, projectId, link, refresh, t }: Props) {
  // Hide a prior URL during render, before effect cleanup runs for a new transport.
  const request = React.useMemo(() => ({ load, projectId, link, refresh }), [load, projectId, link, refresh]);
  const [result, setResult] = React.useState<{
    request: typeof request;
    image: { src: string; onLoad: () => void; onError: () => void } | null;
  }>();
  const image = result?.request === request ? result.image : undefined;
  React.useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    let url: string | undefined;
    function dispose() {
      window.clearTimeout(timer);
      controller.abort();
      if (url) URL.revokeObjectURL(url);
      url = undefined;
    }
    function unavailable() {
      if (signal.aborted) return;
      dispose();
      setResult({ request, image: null });
      request.refresh();
    }
    const timer = window.setTimeout(unavailable, 15_000);
    request.load(request.projectId, request.link, signal).then(blob => {
      if (signal.aborted) return;
      url = URL.createObjectURL(blob);
      setResult({ request, image: { src: url, onLoad: () => window.clearTimeout(timer), onError: unavailable } });
    }).catch(unavailable);
    return dispose;
  }, [request]);

  if (!image) {
    return <p className="mt-1 text-xs text-secondary">
      {t(image === undefined ? "brief.links.loading" : "brief.links.unavailable")}
    </p>;
  }
  return <img alt={t("brief.links.alt", { title: link.target_title ?? link.target_id })}
    className="mt-1 max-h-44 w-full rounded-sm border border-subtle bg-panel object-contain"
    {...image} decoding="async" draggable={false} />;
}

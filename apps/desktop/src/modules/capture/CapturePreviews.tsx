import * as React from "react";
import { Button } from "@atrium/ui";
import { useCaptureI18n } from "./i18n";
import type { PreviewKind, ReadPreview } from "./preview";

interface Props {
  project: string;
  capture: string;
  video: boolean;
  read?: ReadPreview;
}

const buttonClass = "h-auto min-h-6 max-w-full whitespace-normal [overflow-wrap:anywhere]";

export function CapturePreviews({ project, capture, video, read }: Props) {
  const { t } = useCaptureI18n();
  return <section aria-label={t("preview.title")} className="min-w-0 space-y-1.5 border-t border-subtle pt-2 text-xs">
    <strong>{t("preview.title")}</strong>
    <p className="text-muted">{t("preview.note")}</p>
    {read ? <Selection key={`${project}:${capture}:${video}`} {...{ project, capture, video, read }} />
      : <p>{t("preview.unavailable")}</p>}
  </section>;
}

function Selection({ project, capture, video, read }: Required<Props>) {
  const { t } = useCaptureI18n();
  const [kind, select] = React.useState<PreviewKind | null>(null);
  const [attempt, retry] = React.useReducer(n => n + 1, 0);
  const kinds: PreviewKind[] = video ? ["contact_sheet"] : ["thumbnail", "annotated_png"];
  const panel = React.useId();
  const trigger = React.useRef<HTMLButtonElement | null>(null);
  return <div className="space-y-1.5"
    onKeyDown={event => {
      if (event.key === "Escape" && kind) {
        event.stopPropagation();
        select(null);
        trigger.current?.focus();
      }
    }}>
    <div className="flex flex-wrap gap-1">
      {kinds.map(value => <Button key={value} size="xs" variant="secondary" className={buttonClass}
        aria-controls={panel} aria-expanded={kind === value}
        onClick={event => {
          trigger.current = event.currentTarget;
          select(kind === value ? null : value);
        }}>{t(`preview.${value}`)}</Button>)}
    </div>
    <div id={panel} aria-live="polite">
      {kind && <Preview key={`${kind}:${attempt}`} {...{ project, capture, read, kind }}
        onRetry={() => { trigger.current?.focus(); retry(); }} />}
    </div>
  </div>;
}

function Preview({ project, capture, read, kind, onRetry }: {
  project: string; capture: string; read: ReadPreview; kind: PreviewKind; onRetry: () => void;
}) {
  const { t } = useCaptureI18n();
  const request = React.useMemo(() => ({ project, capture, kind, read }), [project, capture, kind, read]);
  const [response, setResponse] = React.useState<{
    request: typeof request; data: Awaited<ReturnType<ReadPreview>> | null;
  }>();
  const result = response?.request === request ? response.data : undefined;
  React.useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    const timer = window.setTimeout(() => {
      controller.abort();
      setResponse({ request, data: null });
    }, 15_000);
    function finish(data: Awaited<ReturnType<ReadPreview>> | null) {
      window.clearTimeout(timer);
      if (!signal.aborted) setResponse({ request, data });
    }
    void request.read(request.project, request.capture, request.kind, signal).then(
      finish, () => finish(null),
    );
    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
  }, [request]);
  if (result === undefined) return <p>{t("preview.loading")}</p>;
  if (!result) return <>
    <p>{t("preview.unavailable")}</p>
    <Button size="xs" variant="secondary" className={buttonClass} onClick={onRetry}>{t("preview.retry")}</Button>
  </>;
  return <figure className="min-w-0">
    <img alt={t(`preview.${kind}`)} className="mx-auto max-h-[30vh] max-w-full object-contain"
      src={`data:image/png;base64,${result.png}`} onError={() => setResponse({ request, data: null })} />
    {result.times && <figcaption>
      <p className="text-muted">{t("preview.times")}</p>
      <ol className="grid grid-cols-2 gap-1 text-center tabular-nums">
        {result.times.map(ms => <li key={ms}>{ms} ms</li>)}
      </ol>
    </figcaption>}
  </figure>;
}

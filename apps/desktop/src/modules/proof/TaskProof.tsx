import * as React from "react";
import { isUuidV7, stableStringify } from "@atrium/annotations";
import {
  Button, Dialog, DialogContent, DialogTitle, DialogTrigger, VisualProofCompare,
  visualProofLabels, type VisualProofCompareView, type VisualProofLocale,
} from "@atrium/ui";
import { ExternalLink, Maximize2, RefreshCw } from "lucide-react";
import type { AtriumApiClient } from "../../lib/api/client";
import { primaryMedia, readProof, useProofMedia } from "./media";
import { parseProof } from "./model";
import { matchesVideo } from "./video";

const messages = {
  en: {
    refresh: "Refresh evidence", expand: "Expand comparison", close: "Close comparison",
    noIntake: "This task has no original capture yet.",
    failed: "Check your access and connection, then try again.",
    unavailable: "Preview unavailable. The file may be inaccessible, expired or unsupported.",
  },
  cs: {
    refresh: "Obnovit důkazy", expand: "Zvětšit porovnání", close: "Zavřít porovnání",
    noIntake: "K tomuto úkolu zatím chybí původní záznam.",
    failed: "Zkontrolujte přístup a připojení a zkuste to znovu.",
    unavailable: "Náhled není dostupný. Soubor může být nepřístupný, prošlý nebo v nepodporovaném formátu.",
  },
};

interface Props {
  client: AtriumApiClient;
  projectId: string;
  taskId: string;
  taskKind: string;
  locale: VisualProofLocale;
  minimumRevision?: number;
  onOpenTask?: (taskId: string, projectId: string) => void;
  renderDecision?: (roundId: string, view: VisualProofCompareView) => React.ReactNode;
}

/** A fresh, account-bound read for each opening or refresh. Nothing goes into the shared query cache. */
export function TaskProof({ client, projectId, taskId, taskKind, minimumRevision, locale, onOpenTask, renderDecision }: Props) {
  const [attempt, refresh] = React.useReducer(n => n + 1, 0);
  const request = React.useMemo(() => ({ client, projectId, taskId, taskKind, minimumRevision, attempt }),
    [client, projectId, taskId, taskKind, minimumRevision, attempt]);
  const [result, setResult] = React.useState<{ request: typeof request; view: VisualProofCompareView | null }>();
  const failed = React.useCallback(() => setResult({ request, view: null }), [request]);
  React.useEffect(() => {
    // A project role, scoped grant or session can change while another window is active.
    const refocus = () => refresh();
    const restored = (event: PageTransitionEvent) => { if (event.persisted) refresh(); };
    window.addEventListener("focus", refocus);
    window.addEventListener("pageshow", restored);
    return () => {
      window.removeEventListener("focus", refocus);
      window.removeEventListener("pageshow", restored);
    };
  }, []);
  const load = React.useCallback(async (signal: AbortSignal) => {
    if (!isUuidV7(request.taskId) || !isUuidV7(request.projectId)) throw new Error("Invalid proof link");
    const response = await request.client.request("GET", `/api/v1/tasks/${request.taskId}/visual-proof`);
    signal.throwIfAborted();
    if (response.status !== 200) throw new Error("Invalid proof response");
    return parseProof(response.data, request);
  }, [request]);
  React.useEffect(() => readProof(load, view => setResult({ request, view }), failed), [load, request, failed]);
  const view = result?.request === request ? result.view : undefined;
  const labels = messages[locale];
  if (!view) {
    return <VisualProofCompare readOnly view={null} locale={locale} loading={view === undefined}
      error={view === null ? labels.failed : null} onRetry={refresh} />;
  }
  return (
    <div data-task-proof={taskId} className="flex min-w-0 flex-col gap-2 wrap-anywhere">
      <div className="flex min-w-0 flex-wrap gap-1">
        <Button size="xs" variant="secondary" onClick={refresh}>
          <RefreshCw className="size-3" aria-hidden="true" />
          {labels.refresh}
        </Button>
        {onOpenTask && (
          <Button size="xs" variant="secondary" onClick={() => onOpenTask(taskId, projectId)}>
            <ExternalLink className="size-3" aria-hidden="true" />
            {visualProofLabels(locale).openTask}
          </Button>
        )}
      </div>
      {!view.has_original && <p role="status" className="text-sm text-secondary">{labels.noIntake}</p>}
      {(view.has_original || view.has_proof) &&
        <Comparison client={client} view={view} locale={locale} load={load} revokeAccess={failed}
          renderDecision={renderDecision} />}
    </div>
  );
}

function Comparison({ client, view, locale, load, revokeAccess, renderDecision }: {
  client: AtriumApiClient;
  view: VisualProofCompareView;
  locale: VisualProofLocale;
  load: (signal: AbortSignal) => Promise<VisualProofCompareView>;
  revokeAccess: () => void;
  renderDecision?: Props["renderDecision"];
}) {
  const labels = messages[locale];
  const [expanded, setExpanded] = React.useState(false);
  const [selectedId, select] = React.useState(view.latest_proof_round?.id);
  const selected = view.rounds?.find(item => item.id === selectedId);
  const original = primaryMedia(view.original_artifacts);
  const compared = primaryMedia(selected?.artifact_details);
  const [checking, setChecking] = React.useState(false);
  const [displayed, setDisplayed] = React.useState<string>();
  const pending = React.useRef<(() => void) | null>(null);
  React.useEffect(() => () => pending.current?.(), []);
  const onDenied = React.useCallback((status: number) => {
    if (status === 401) return revokeAccess();
    // Both panes can fail together. Keep the existing media requests mounted
    // so a file-only restriction does not trigger another download.
    if (pending.current) return;
    setChecking(true);
    pending.current = readProof(async signal => {
      const fresh = await load(signal);
      // Only the response timestamp may change, including for historical rounds.
      if (stableStringify({ ...fresh, generated_at: view.generated_at }) !== stableStringify(view)) {
        throw new Error("Proof changed during access check");
      }
    }, () => {
      pending.current = null;
      setChecking(false);
    }, revokeAccess);
  }, [load, view, revokeAccess]);
  const left = useProofMedia(client, view, view.original_round ?? undefined, original, onDenied);
  const right = useProofMedia(client, view, selected,
    original?.artifact_id === compared?.artifact_id ? undefined : compared, onDenied);
  if (checking) return <VisualProofCompare readOnly view={null} locale={locale} loading />;
  const checkMedia = ({ target, type }: Pick<Event, "target" | "type">) => {
    // Error events can come from the <source> as well as the media element.
    // Only the URL that failed may be discarded, including after a round change.
    const video = target instanceof HTMLVideoElement ? target : undefined;
    const src = video ? video.currentSrc || video.querySelector("source")?.src || video.src :
      target instanceof HTMLImageElement || target instanceof HTMLSourceElement ? target.src : undefined;
    if (!src) return;
    const media = src === left.url ? left : src === right.url ? right : null;
    if (!media) return;
    if (type === "error" || (video && media.video && (type === "loadedmetadata" || video.readyState > 0) &&
      !matchesVideo(video, media.video))) {
      media.discard?.();
      setDisplayed(undefined);
    } else if (media === right && (type === "load" || type === "loadeddata")) {
      setDisplayed(src);
    }
  };
  const eligible = selected?.id === view.latest_proof_round?.id && selected?.kind === "proof" &&
    view.latest_proof_is_latest_round && view.needs_confirmation && view.has_original &&
    !!right.url && right.url === displayed && !left.loading && !!left.url &&
    view.original_round?.artifacts.length === view.original_artifacts?.length &&
    selected.artifacts.length === view.proof_artifacts?.length &&
    view.original_artifacts?.every(file => file.available) && view.proof_artifacts?.every(file => file.available);
  const content = (
    <div className="min-w-0" onErrorCapture={checkMedia} onLoadedMetadataCapture={checkMedia}
      onLoadCapture={checkMedia} onLoadedDataCapture={checkMedia}
      onTimeUpdateCapture={checkMedia} onDurationChangeCapture={checkMedia}
      ref={root => {
        // The native video resize event does not bubble and React only
        // exposes onResize directly on the video element.
        if (!root) return;
        root.addEventListener("resize", checkMedia, true);
        return () => root.removeEventListener("resize", checkMedia, true);
      }}>
      <VisualProofCompare
        readOnly view={view} locale={locale} labels={{ artifactUnavailable: labels.unavailable }}
        selectedRoundId={selectedId} onRoundChange={id => { setDisplayed(undefined); select(id); }}
        mediaLoading={left.loading || right.loading}
        artifactUrl={id => {
          if (id === original?.artifact_id) return left.url ?? "";
          if (id === compared?.artifact_id) return right.url ?? "";
          return "";
        }}
      />
      {eligible && selected && renderDecision?.(selected.id, view)}
    </div>
  );
  return (
    <Dialog open={expanded} onOpenChange={next => { setDisplayed(undefined); setExpanded(next); }}>
      <DialogTrigger asChild>
        <Button variant="secondary" size="xs" className="self-start">
          <Maximize2 className="size-3" aria-hidden="true" />
          {labels.expand}
        </Button>
      </DialogTrigger>
      {expanded ? (
        <DialogContent aria-describedby={undefined} closeLabel={labels.close}
          className="flex max-h-[calc(100dvh-2rem)] max-w-7xl flex-col gap-2 p-3">
          <DialogTitle className="mr-7 truncate">{view.task.title}</DialogTitle>
          <div className="min-h-0 min-w-0 overflow-auto">{content}</div>
        </DialogContent>
      ) : content}
    </Dialog>
  );
}

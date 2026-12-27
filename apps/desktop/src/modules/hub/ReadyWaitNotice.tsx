import { useQuery } from "@tanstack/react-query";
import { AlertTriangle, ChevronDown, Clock } from "lucide-react";
import { Badge, cn } from "@atrium/ui";
import { queryKeys } from "../../lib/events/reconcile";
import type { HubMessageKey } from "./catalog";
import { useHubI18n } from "./i18n";
import { ResumeProjectQueue } from "./ResumeProjectQueue";
import type { HubApi, ReadyWaitView } from "./types";

/** Poll interval for live diagnostics when no realtime event (e.g. an incident event) arrives. */
export const READY_WAIT_REFRESH_MS = 15_000;

export interface ReadyWaitNoticeProps {
  api: HubApi;
  projectId: string;
  projectName?: string;
  canResume?: boolean;
}

/**
 * Deterministic supervisor Ready-queue explanation/recommendation banner (AT-S04).
 * Healthy state renders nothing; actionable incidents use an alert role, legitimate waits use a
 * status region so operators can see why Ready work is waiting without false alarms.
 */
export function ReadyWaitNotice({ api, projectId, projectName, canResume }: ReadyWaitNoticeProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const readyWaitQuery = useQuery({
    queryKey: queryKeys.readyWait(projectId),
    queryFn: () => api.getReadyWait(projectId),
    // Waiting causes can change with time alone (threshold crossed, schedule window, worker
    // heartbeat loss) without emitting an incident event, so keep diagnostics fresh by polling.
    refetchInterval: READY_WAIT_REFRESH_MS,
  });
  const view: ReadyWaitView | null = readyWaitQuery.data ?? null;

  if (!view || view.project_id !== projectId || (view.state === "healthy" && !view.hold)) return null;
  const alert = view.state === "alert" && view.alert;
  const hold = alert ? undefined : view.hold;
  const designWait = view.cause === "dependencies" && (view.design_waiting_count ?? 0) > 0;
  const captureWait = view.cause === "dependencies" && (view.capture_waiting_count ?? 0) > 0;
  // The same task may need both sources. Never add the counts together.
  const allVisual = (designWait && view.design_waiting_count === view.primary_task_count) ||
    (captureWait && view.capture_waiting_count === view.primary_task_count);
  const heading = hold ? t(`readyWait.hold.${hold.reason}`)
    : view.state === "suppressed" ? t("readyWait.suppressed")
    : allVisual && designWait && captureWait ? t("readyWait.visualTitle")
    : allVisual && captureWait ? t("readyWait.captureTitle")
    : allVisual ? t("readyWait.designTitle")
    : t(`readyWait.cause.${view.cause ?? "none"}` as HubMessageKey);
  // Display metrics scoped to the primary cause/disposition so an older legitimate wait never
  // inflates the actionable incident count or age shown for an alert.
  const taskCount = hold?.ready_count ??
    (view.primary_task_count > 0 ? view.primary_task_count : view.long_waiting_count);
  const taskLabel = taskCount === 1 ? "readyWait.taskOne"
    : i18n.locale === "cs" && taskCount >= 2 && taskCount <= 4 ? "readyWait.taskFew" : "readyWait.taskOther";
  const oldestWaitMs = hold ? undefined : view.primary_oldest_wait_ms ?? view.oldest_wait_ms;
  const oldestMinutes =
    oldestWaitMs !== undefined ? Math.max(0, Math.floor(oldestWaitMs / 60_000)) : 0;

  return (
    <section
      role={alert ? "alert" : "status"}
      data-hub-ready-wait={hold ? "suppressed" : view.state}
      data-ready-wait-cause={hold?.reason ?? view.cause ?? "none"}
      aria-label={t("readyWait.title")}
      className={cn(
        "max-h-[35%] shrink-0 overflow-y-auto border-b px-3 py-1 text-xs [overflow-wrap:anywhere]",
        alert
          ? "border-danger-border bg-danger-bg text-danger"
          : "border-subtle bg-panel text-secondary",
      )}
    >
      <details className="group" key={`${projectId}:${hold?.reason ?? `${view.state}:${view.cause}`}`}>
        <summary className="flex min-h-7 cursor-pointer list-none flex-wrap items-center gap-x-2 gap-y-1 rounded-sm focus-visible:outline-2 focus-visible:outline-focus-ring">
          {alert ? (
            <AlertTriangle className="size-3.5 shrink-0" aria-hidden="true" />
          ) : (
            <Clock className="size-3.5 shrink-0" aria-hidden="true" />
          )}
          <strong className="font-semibold">{heading}</strong>
          <Badge variant="outline" data-ready-wait-count={taskCount}>
            {t(taskLabel, { count: i18n.formatNumber(taskCount) })}
          </Badge>
          {oldestWaitMs != null && (
            <span data-ready-wait-oldest>
              {t("readyWait.oldest", { minutes: i18n.formatNumber(oldestMinutes) })}
            </span>
          )}
          <span className="ml-auto inline-flex items-center gap-1">
            {t("readyWait.details")}
            <ChevronDown className="size-3.5 group-open:rotate-180" aria-hidden="true" />
          </span>
        </summary>
        {hold ? (
          <div className="my-1 flex flex-wrap items-center gap-2">
            <p className="min-w-0 flex-1 basis-64">{t(`readyWait.hint.${hold.reason}`)}</p>
            {canResume && projectName && !readyWaitQuery.isError && (
              <ResumeProjectQueue api={api} projectId={projectId} projectName={projectName} hold={hold} />
            )}
          </div>
        ) : (
          <>
            {!allVisual && view.cause === "dependencies" && <p className="my-1">{t("readyWait.prerequisites")}</p>}
            {designWait && <p className="my-1">{t("readyWait.designAction")}</p>}
            {captureWait && <p className="my-1">{t("readyWait.captureAction")}</p>}
          </>
        )}
        {!hold && !allVisual && (
          <>
            <p className="mt-1" data-ready-wait-summary>{view.summary}</p>
            <dl className="my-1 grid gap-1 sm:grid-cols-[7rem_minmax(0,1fr)]">
              <dt className="font-semibold">{t("readyWait.explanationLabel")}</dt>
              <dd data-ready-wait-explanation>{view.explanation}</dd>
              <dt className="font-semibold">{t("readyWait.recommendationLabel")}</dt>
              <dd data-ready-wait-recommendation>{view.recommendation}</dd>
            </dl>
          </>
        )}
      </details>
    </section>
  );
}

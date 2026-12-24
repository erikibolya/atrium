import { useQuery } from "@tanstack/react-query";
import { AlertTriangle, Clock } from "lucide-react";
import { Badge, cn } from "@atrium/ui";
import { queryKeys } from "../../lib/events/reconcile";
import type { HubMessageKey } from "./catalog";
import { useHubI18n } from "./i18n";
import type { HubApi, ReadyWaitView } from "./types";

/** Poll interval for live diagnostics when no realtime event (e.g. an incident event) arrives. */
export const READY_WAIT_REFRESH_MS = 15_000;

export interface ReadyWaitNoticeProps {
  api: HubApi;
  projectId: string;
}

/**
 * Deterministic supervisor Ready-queue explanation/recommendation banner (AT-S04).
 * Healthy state renders nothing; actionable incidents use an alert role, legitimate waits use a
 * status region so operators can see why Ready work is waiting without false alarms.
 */
export function ReadyWaitNotice({ api, projectId }: ReadyWaitNoticeProps) {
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

  if (!view || view.state === "healthy") return null;
  const alert = view.state === "alert" && view.alert;
  const causeKey = view.cause
    ? (`readyWait.cause.${view.cause}` as HubMessageKey)
    : null;
  const causeLabel = causeKey
    ? t(causeKey)
    : t(view.state === "waiting" ? "readyWait.cause.none" : "readyWait.suppressed");
  const heading =
    view.state === "alert"
      ? t("readyWait.alert", { cause: causeLabel })
      : view.state === "waiting"
        ? t("readyWait.waiting", { cause: causeLabel })
        : t("readyWait.suppressed");
  // Display metrics scoped to the primary cause/disposition so an older legitimate wait never
  // inflates the actionable incident count or age shown for an alert.
  const taskCount =
    view.primary_task_count > 0 ? view.primary_task_count : view.long_waiting_count;
  const oldestWaitMs = view.primary_oldest_wait_ms ?? view.oldest_wait_ms;
  const oldestMinutes =
    oldestWaitMs !== undefined ? Math.max(0, Math.floor(oldestWaitMs / 60_000)) : 0;

  return (
    <section
      role={alert ? "alert" : "status"}
      data-hub-ready-wait={view.state}
      data-ready-wait-cause={view.cause ?? "none"}
      aria-label={t("readyWait.title")}
      className={cn(
        "shrink-0 border-b px-3 py-2 text-xs",
        alert
          ? "border-danger-border bg-danger-bg text-danger"
          : view.state === "waiting"
            ? "border-warning-border bg-warning-bg text-warning"
            : "border-subtle bg-panel text-secondary",
      )}
    >
      <div className="flex flex-wrap items-center gap-2">
        {alert ? (
          <AlertTriangle className="size-3.5 shrink-0" aria-hidden="true" />
        ) : (
          <Clock className="size-3.5 shrink-0" aria-hidden="true" />
        )}
        <strong className="font-semibold">{heading}</strong>
        <Badge variant="outline" data-ready-wait-count={taskCount}>
          {t("readyWait.taskCount", { count: taskCount })}
        </Badge>
        {oldestWaitMs !== undefined ? (
          <span data-ready-wait-oldest>
            {t("readyWait.oldest", { minutes: oldestMinutes })}
          </span>
        ) : null}
      </div>
      <p className="mt-1" data-ready-wait-summary>
        {view.summary}
      </p>
      <dl className="mt-1 grid gap-1 sm:grid-cols-[7rem_1fr]">
        <dt className="font-semibold">{t("readyWait.explanationLabel")}</dt>
        <dd data-ready-wait-explanation>{view.explanation}</dd>
        <dt className="font-semibold">{t("readyWait.recommendationLabel")}</dt>
        <dd data-ready-wait-recommendation>{view.recommendation}</dd>
      </dl>
    </section>
  );
}

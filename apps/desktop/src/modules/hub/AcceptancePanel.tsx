import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Badge, Button } from "@atrium/ui";
import { queryKeys } from "../../lib/events/reconcile";
import { useHubI18n } from "./i18n";
import type { HubMessageKey } from "./catalog";
import type { HubApi, GoalAcceptance } from "./types";

const reasons: Record<string, HubMessageKey> = {
  goal_evidence_missing: "acceptance.missing",
  goal_scope_incomplete: "acceptance.incomplete",
  goal_external_dependency: "acceptance.external",
  goal_check_failed: "acceptance.failed",
  goal_duplicate_pending: "acceptance.duplicate",
};

const outcomes: Record<string, HubMessageKey> = {
  offline: "acceptance.offline", denied: "acceptance.denied", stale: "acceptance.stale",
  connected: "acceptance.connected", skipped: "acceptance.skipped", passed: "acceptance.passed",
  failed: "acceptance.failed", unconfirmed_build: "acceptance.unconfirmed",
};

export function acceptanceReason(reason?: string | null): HubMessageKey | undefined {
  return reason && Object.hasOwn(reasons, reason) ? reasons[reason] : undefined;
}

export function AcceptancePanel({ api, projectId, taskId, canReview }: {
  api: HubApi; projectId: string; taskId?: string; canReview: boolean;
}) {
  const { t, formatDate } = useHubI18n();
  const client = useQueryClient();
  const queryKey = [...queryKeys.environments(projectId), "acceptance"];
  const query = useQuery({ queryKey, queryFn: () => api.listAcceptance(projectId), refetchInterval: 30000 });
  const repeat = useMutation({
    mutationFn: (item: GoalAcceptance) => api.repeatAcceptance(item.task_id, item.revision),
    onSuccess: async (_, item) => {
      await Promise.all([queryKey, queryKeys.task(item.task_id), queryKeys.board(projectId)].map(
        (key) => client.invalidateQueries({ queryKey: key }),
      ));
    },
  });
  const items = (query.data ?? []).filter((item) => taskId ? item.task_id === taskId :
    item.status !== "cancelled" && item.checks.some((check) => check.service));
  if (taskId && !items.length && !query.error) return null;
  return (
    <section aria-label={t(taskId ? "acceptance.title" : "acceptance.services")}
      className="my-2 grid min-w-0 gap-2 rounded-md border border-subtle bg-panel p-3 text-xs">
      <h3 className="font-semibold text-primary">{t(taskId ? "acceptance.title" : "acceptance.services")}</h3>
      {query.error || repeat.error ? <p role="alert">{t("acceptance.error")}</p> : null}
      {!query.isPending && !query.error && items.length === 0 ? <p>{t("acceptance.empty")}</p> : null}
      {items.map((item) => {
        const passed = item.checks.filter((c) => c.outcome === "passed" && (item.accepted_at || c.fresh)).length;
        const canRepeat = canReview && item.status === "blocked" && Boolean(acceptanceReason(item.reason))
          && item.reason !== "goal_scope_incomplete" && Boolean(item.build_commit || item.reason === "goal_duplicate_pending");
        return (
          <article key={item.version} className="grid gap-1 break-words border-t border-subtle pt-2">
            <div className="flex flex-wrap items-center gap-2">
              <span className="font-medium">{item.title}</span>
              <Badge variant={item.accepted_at ? "outline" : "warning"}>{passed}/{item.checks.length} {t("acceptance.verified")}</Badge>
              {item.build_commit && <code title={item.build_commit}>{item.build_commit.slice(0, 10)}</code>}
            </div>
            {item.checks.filter((check) => taskId || check.service).map((check) => (
              <div key={check.key} className="grid gap-1 py-1">
                {check.service && <strong>{check.service.environment} · {check.service.operation}</strong>}
                {check.deployment_id && check.deployment_commit && check.deployment_commit !== item.build_commit && !item.accepted_at && (
                  <span className="text-secondary">
                    {t("acceptance.deployedBuild")}: <code title={check.deployment_commit}>{check.deployment_commit.slice(0, 10)}</code>
                  </span>
                )}
                {taskId && check.source && <blockquote className="border-l border-default pl-2">{check.source}</blockquote>}
                {taskId && check.initial && <span className="text-secondary">{check.initial}</span>}
                <span>{check.expected} · {t(check.outcome === "passed" && !item.accepted_at && !check.fresh
                  ? "acceptance.stale" : outcomes[check.outcome ?? ""] ?? "acceptance.missing")}</span>
                {check.service && !check.environment_id && <span className="text-warning">{t("acceptance.unconfigured")}</span>}
                {check.service && check.environment_id && check.deployment_id === null && !item.accepted_at
                  && check.outcome !== "unconfirmed_build" && <span className="text-warning">{t("acceptance.unconfirmed")}</span>}
                {taskId && <span className="text-secondary">{check.test}</span>}
                <span className="text-muted">
                  {t("acceptance.contact")}: {check.reported_at ? formatDate(check.reported_at) : "—"} · {t("acceptance.success")}: {check.last_success ? formatDate(check.last_success) : "—"}
                  {check.data_at_ms ? ` · ${t("acceptance.data")}: ${formatDate(new Date(check.data_at_ms).toISOString())}` : ""}
                  {!item.accepted_at && check.reported_at && !check.fresh && check.outcome !== "passed" && check.outcome !== "stale"
                    ? ` · ${t("acceptance.stale")}` : ""}
                </span>
              </div>
            ))}
            {canRepeat && <Button size="sm" variant="secondary" className="justify-self-start" disabled={repeat.isPending}
              onClick={() => repeat.mutate(item)}>{t("acceptance.repeat")}</Button>}
            {repeat.isSuccess && repeat.variables.task_id === item.task_id && <p role="status">{t("acceptance.requested")}</p>}
          </article>
        );
      })}
    </section>
  );
}

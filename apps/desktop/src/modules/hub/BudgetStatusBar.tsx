import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import { Badge } from "@atrium/ui";
import { queryKeys } from "../../lib/events/reconcile";
import type { HubMessageKey } from "./catalog";
import { useHubI18n } from "./i18n";
import type { HubApi } from "./types";

/** Polling interval while the Hub budget status bar is mounted so spend/waits stay fresh. */
export const BUDGET_STATUS_REFRESH_MS = 5_000;

export interface BudgetStatusBarProps {
  api: HubApi;
  projectId: string;
  taskId?: string;
}

const BUDGET_REASON_KEYS: Record<string, HubMessageKey> = {
  project_budget_exceeded: "budgetStatus.reason.project_budget_exceeded",
  daily_budget_exceeded: "budgetStatus.reason.daily_budget_exceeded",
  task_budget_exceeded: "budgetStatus.reason.task_budget_exceeded",
  unknown_cost: "budgetStatus.reason.unknown_cost",
  unknown_tokens: "budgetStatus.reason.unknown_tokens",
  wait: "budgetStatus.reason.wait",
  allow: "budgetStatus.reason.allow",
  block: "budgetStatus.reason.block",
};

function formatRemaining(
  remaining: number | undefined,
  i18n: ReturnType<typeof useHubI18n>,
): string {
  if (remaining === undefined) return i18n.t("budgetStatus.unlimited");
  return i18n.formatCost(remaining);
}

function formatRemainingTokens(
  remaining: number | undefined,
  i18n: ReturnType<typeof useHubI18n>,
): string {
  if (remaining === undefined) return i18n.t("budgetStatus.unlimited");
  return i18n.formatNumber(remaining);
}

function tokenBalanceApplicable(
  remaining: number | undefined,
  limit: number | undefined,
): boolean {
  return remaining !== undefined || limit !== undefined;
}

export function BudgetStatusBar({ api, projectId, taskId }: BudgetStatusBarProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const query = useQuery({
    queryKey: queryKeys.budgetStatus(projectId, taskId),
    queryFn: () => api.getBudgetStatus(projectId, taskId),
    refetchInterval: BUDGET_STATUS_REFRESH_MS,
    refetchIntervalInBackground: true,
  });
  const status = query.data;
  if (!status) return null;
  const waits = status.waits ?? [];
  const taskScope = status.task_id ?? taskId;
  const showProjectTokens = tokenBalanceApplicable(
    status.project_remaining_tokens,
    status.project_limit_tokens,
  );
  const showDailyTokens = tokenBalanceApplicable(
    status.daily_remaining_tokens,
    status.daily_limit_tokens,
  );
  const showTaskTokens =
    taskScope !== undefined &&
    tokenBalanceApplicable(status.task_remaining_tokens, status.task_limit_tokens);
  // An unrestricted project has no balance to display. Never hide a wait or missing usage.
  if (status.decision === "allow" && !waits.length && !status.reasons?.length &&
    !status.unknown_cost_entries && !status.unknown_token_entries &&
    !showProjectTokens && !showDailyTokens && !showTaskTokens &&
    status.project_remaining_micros == null && status.project_limit_micros == null &&
    status.daily_remaining_micros == null && status.daily_limit_micros == null &&
    status.task_remaining_micros == null && status.task_limit_micros == null) return null;
  return (
    <div
      role="status"
      aria-label={t("budgetStatus.aria")}
      data-hub-budget-status="true"
      data-budget-decision={status.decision}
      className="flex shrink-0 flex-wrap items-center gap-2 border-b border-subtle bg-panel px-3 py-1 text-xs text-secondary"
    >
      <span className="font-semibold text-primary">{t("budgetStatus.title")}</span>
      <span data-budget-project-remaining={status.project_remaining_micros ?? "unlimited"}>
        {t("budgetStatus.remaining", {
          amount: formatRemaining(status.project_remaining_micros, i18n),
        })}
      </span>
      {showProjectTokens ? (
        <span
          data-budget-project-tokens-remaining={status.project_remaining_tokens ?? "unlimited"}
        >
          {t("budgetStatus.projectTokensRemaining", {
            amount: formatRemainingTokens(status.project_remaining_tokens, i18n),
          })}
        </span>
      ) : null}
      <span data-budget-daily-remaining={status.daily_remaining_micros ?? "unlimited"}>
        {t("budgetStatus.dailyRemaining", {
          amount: formatRemaining(status.daily_remaining_micros, i18n),
        })}
      </span>
      {showDailyTokens ? (
        <span data-budget-daily-tokens-remaining={status.daily_remaining_tokens ?? "unlimited"}>
          {t("budgetStatus.dailyTokensRemaining", {
            amount: formatRemainingTokens(status.daily_remaining_tokens, i18n),
          })}
        </span>
      ) : null}
      {taskScope !== undefined ? (
        <>
          <span data-budget-task-remaining={status.task_remaining_micros ?? "unlimited"}>
            {t("budgetStatus.taskRemaining", {
              amount: formatRemaining(status.task_remaining_micros, i18n),
            })}
          </span>
          {showTaskTokens ? (
            <span data-budget-task-tokens-remaining={status.task_remaining_tokens ?? "unlimited"}>
              {t("budgetStatus.taskTokensRemaining", {
                amount: formatRemainingTokens(status.task_remaining_tokens, i18n),
              })}
            </span>
          ) : null}
        </>
      ) : null}
      {status.unknown_cost_entries > 0 ? (
        <Badge variant="warning" data-budget-unknown-cost={status.unknown_cost_entries}>
          {t("budgetStatus.unknownCost", {
            count: i18n.formatNumber(status.unknown_cost_entries),
          })}
        </Badge>
      ) : null}
      {status.unknown_token_entries > 0 ? (
        <Badge variant="warning" data-budget-unknown-tokens={status.unknown_token_entries}>
          {t("budgetStatus.unknownTokens", {
            count: i18n.formatNumber(status.unknown_token_entries),
          })}
        </Badge>
      ) : null}
      {waits.length > 0 ? (
        <div
          data-budget-wait-count={waits.length}
          className="flex flex-wrap items-center gap-1.5"
        >
          <Badge variant="warning">
            {t("budgetStatus.waitingCount", {
              count: i18n.formatNumber(waits.length),
            })}
          </Badge>
          {waits.slice(0, 3).map((wait) => {
            const reasonKey = BUDGET_REASON_KEYS[wait.reason_code];
            const reason = reasonKey ? t(reasonKey) : wait.reason_code;
            return (
              <span
                key={wait.task_id}
                data-budget-wait-reason={wait.reason_code}
                data-budget-wait-task={wait.task_id}
                className="text-warning"
                title={wait.task_title}
              >
                {t("budgetStatus.waiting", { reason })}
              </span>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}

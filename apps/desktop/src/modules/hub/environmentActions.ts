import * as React from "react";
import { skipToken, useQuery, useQueryClient, type QueryClient, type QueryKey } from "@tanstack/react-query";
import { queryKeys } from "../../lib/events/reconcile";
import type { HubMessageKey } from "./catalog";
import { blocksResubmission, isNetworkError } from "./errors";
import { matchesProductionTarget } from "./deployments";
import type { EnvironmentDeploymentView, EnvironmentView, ProductionTargetView } from "./environments";
import { HubApiError } from "./types";

type CheckResult = {
  beta: boolean;
  history?: string;
  production: boolean;
};

interface Operation {
  pending: string | null;
  check?: CheckResult;
}

export type RunEnvironmentAction = (
  key: string,
  action: () => Promise<EnvironmentDeploymentView | void>,
  successKey?: HubMessageKey,
  lane?: EnvironmentView,
  onRejected?: (error: HubApiError) => void,
) => Promise<"done" | "refresh" | "rejected">;

export function currentQuery(client: QueryClient, key: QueryKey, displayed?: unknown): boolean {
  const state = client.getQueryState(key);
  return state?.status === "success" && state.fetchStatus === "idle" && !state.isInvalidated &&
    (displayed === undefined || state.data === displayed);
}

/** Retain the in-flight write or unknown outcome across tab changes. An SSE
 * refetch alone cannot acknowledge an ambiguous deployment. */
export function useEnvironmentActions(project: string, select: (id: string) => void) {
  const client = useQueryClient();
  const operationKey = ["environment-operation", project] as const;
  const operation = useQuery<Operation | null>({
    queryKey: operationKey, queryFn: skipToken, initialData: null, gcTime: Infinity,
  }).data;
  const [notice, setNotice] = React.useState<HubMessageKey | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const root = queryKeys.environments(project);
  const refreshAll = async () => {
    await Promise.all([
      client.invalidateQueries({ queryKey: root }),
      client.invalidateQueries({ queryKey: queryKeys.taskDeploymentsAll, predicate: query => query.meta?.projectId === project }),
    ]);
  };
  const refreshStatus = async () => {
    if (client.getQueryData<Operation>(operationKey)?.pending) return;
    await refreshAll();
    if (client.getQueryData(operationKey) !== operation || !currentQuery(client, root)) return;
    const check = operation?.check;
    if (check?.beta && (!currentQuery(client, [...root, "candidates"]) ||
        !currentQuery(client, queryKeys.candidateTasks(project)))) return;
    if (check?.history) {
      const lane = [...root, check.history];
      const environments = client.getQueryData<EnvironmentView[]>(root);
      if (!environments) return;
      if (environments.some(env => env.id === check.history)) {
        if (!currentQuery(client, [...lane, "deployments"]) || !currentQuery(client, [...lane, "events"])) return;
        if (check.production) {
          const targetKey = [...lane, "production-target"];
          const target = client.getQueryData<ProductionTargetView>(targetKey);
          if (!target || !currentQuery(client, targetKey) || !matchesProductionTarget(environments, target)) return;
        }
      }
    }
    client.setQueryData(operationKey, null);
    setActionError(null);
  };

  const runAction: RunEnvironmentAction = async (key, action, successKey, lane, onRejected) => {
    if (client.getQueryData(operationKey) || !currentQuery(client, root)) return "rejected";
    client.setQueryData<Operation>(operationKey, { pending: key });
    setActionError(null);
    setNotice(null);
    const beta = key === "candidate:create" || key.startsWith("promote:");
    let check: CheckResult | undefined;
    try {
      const receipt = await action();
      const failed = receipt && key !== `cancel:${receipt.id}` &&
        ["failed", "cancelled", "rolled_back"].includes(receipt.status);
      if (failed) {
        setActionError(new HubApiError(409, { code: "deployment_incomplete" }));
      } else if (successKey) {
        setNotice(receipt && receipt.status === "queued" && lane?.kind === "production"
          ? "environments.production.vote" : successKey);
      }
      if (receipt) select(receipt.environment_id);
      await refreshAll();
      return "done";
    } catch (caught) {
      if (blocksResubmission(caught) || isNetworkError(caught) || !(caught instanceof HubApiError) || caught.status >= 500) {
        setActionError(caught);
        check = { beta, history: lane?.id, production: lane?.kind === "production" };
        if (lane) select(lane.id);
        return "refresh";
      }
      // The surrounding panel is inert while a confirmation dialog is open.
      if (onRejected) onRejected(caught);
      else setActionError(caught);
      if (caught.status === 409 || caught.status === 422) await refreshAll();
      return "rejected";
    } finally {
      client.setQueryData<Operation | null>(operationKey, check ? { pending: null, check } : null);
    }
  };

  return {
    pending: operation?.pending ?? null, check: operation?.check, notice, actionError,
    refreshStatus, runAction,
  };
}

import type * as React from "react";
import { AlertTriangle } from "lucide-react";
import { Badge, cn } from "@atrium/ui";
import { useHubI18n } from "./i18n";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { queryKeys, visibleTaskRows } from "../../lib/events/reconcile";
import { blocksResubmission, requireResponseMatch } from "./errors";
import type { AgentRosterView, HubApi, ModelAvailabilityPauseView, RoleView } from "./types";

type HubTranslate = ReturnType<typeof useHubI18n>["t"];

// A transient outage may retain confirmed pauses. Replace the cached snapshot
// on access loss or a mismatched reply, including for any later offline reads.
export function useModelAvailability(api: HubApi, projectId: string) {
  const client = useQueryClient();
  const query = useQuery({
    queryKey: [...queryKeys.roster(projectId), "model-availability"],
    retry: false,
    gcTime: 0,
    queryFn: async () => {
      try {
        const pauses = await api.listModelAvailability(projectId);
        requireResponseMatch(Array.isArray(pauses) && pauses.every(item => item?.project_id === projectId &&
          Boolean(item.id) && Boolean(item.task_id) && ["active", "resolved"].includes(item.status)));
        const active = pauses.filter(item => item.status === "active");
        return { items: visibleTaskRows(client, projectId, active), rejected: false };
      } catch (error) {
        if (blocksResubmission(error)) return { items: [], rejected: true };
        throw error;
      }
    },
  });
  return { data: query.data?.items, isFetching: query.isFetching, isError: query.isError || query.data?.rejected };
}

export function roleModelSource(role: RoleView) {
  return role.effective_model_source ?? role.effective_source ??
    (role.model?.trim() ? (role.team_id ? "team_role" : "project_role") : "worker_default");
}

export function agentModel(t: HubTranslate, agent: AgentRosterView, role?: RoleView) {
  const reported = agent.effective_model_source ?? agent.effective_source;
  const hasEffective = !!(reported || agent.effective_model?.trim() || agent.effective_model_name?.trim());
  const inherited = !hasEffective && !agent.model?.trim() ? role : undefined;
  const item = inherited ?? agent;
  const source = reported ?? (agent.model?.trim() ? "agent" : inherited ? roleModelSource(inherited) : "worker_default");
  const unset = !hasEffective && !item.model?.trim() && !item.effective_model?.trim() &&
    !item.effective_model_name?.trim() && !item.effective_model_source && !item.effective_source;
  return {
    effective: unset ? t("hub.roster.modelUnset") : effectiveModelLabel(t, item),
    variant: effectiveVariant(item), source, hasEffective,
  };
}

export interface RunSnapshotSource {
  runId: string;
  taskRoleKey?: string;
  taskTeamId?: string;
  agentId?: string;
  temporaryAgentId?: string;
  agentTeamId?: string;
  agentModel?: string;
  agentModelSource?: string;
  reviewerAgentId?: string;
  reviewerTeamId?: string;
  reviewerModel?: string;
  reviewerModelSource?: string;
}

export interface RoleRunSnapshot {
  runId: string;
  kind: "agent" | "reviewer";
  roleKey: string;
  roleName: string;
  agentId?: string;
  teamId?: string;
  model: string;
  source?: string;
}

const CANONICAL_ROLE_DEFAULT_NAMES: Record<string, string> = {
  designer: "Designer",
  programmer: "Programmer",
  reviewer: "Reviewer",
  orchestrator: "Orchestrator",
  qa: "QA",
};

/** Localizes the canonical role keys while preserving custom project role names. */
export function localizedRoleName(
  t: HubTranslate,
  roleKey: string | undefined,
  fallbackName?: string,
): string {
  const trimmed = fallbackName?.trim();
  const defaultName = roleKey && Object.hasOwn(CANONICAL_ROLE_DEFAULT_NAMES, roleKey)
    ? CANONICAL_ROLE_DEFAULT_NAMES[roleKey] : undefined;
  if (trimmed && defaultName && trimmed.toLowerCase() !== defaultName.toLowerCase()) {
    return trimmed;
  }
  switch (roleKey) {
    case "designer":
      return t("knowledge.role.designer");
    case "programmer":
      return t("knowledge.role.programmer");
    case "reviewer":
      return t("knowledge.role.reviewer");
    case "orchestrator":
      return t("knowledge.role.orchestrator");
    case "qa":
      return t("knowledge.role.qa");
    default:
      return trimmed || roleKey || t("hub.roster.unknownRole");
  }
}

/**
 * Groups run model snapshots by role so the operator sees the task-role snapshot on that role
 * (admin/role agent) and the independent reviewer snapshot on the reviewer role. The agent and
 * reviewer selections stay separate even when they resolve to the same string.
 */
export function groupRunSnapshotsByRole(
  sources: RunSnapshotSource[],
  roleNameFor: (roleKey: string, teamId?: string) => string,
): Map<string, RoleRunSnapshot[]> {
  const grouped = new Map<string, RoleRunSnapshot[]>();
  const push = (snapshot: RoleRunSnapshot) => {
    const existing = grouped.get(snapshot.roleKey) ?? [];
    if (
      existing.some(
        (entry) =>
          entry.runId === snapshot.runId &&
          entry.kind === snapshot.kind &&
          entry.model === snapshot.model,
      )
    ) {
      return;
    }
    existing.push(snapshot);
    grouped.set(snapshot.roleKey, existing);
  };
  for (const source of sources) {
    const taskRoleKey = source.taskRoleKey?.trim();
    const agentTeamId =
      source.agentTeamId?.trim() || source.taskTeamId?.trim() || undefined;
    if (taskRoleKey && source.agentModel?.trim()) {
      push({
        runId: source.runId,
        kind: "agent",
        roleKey: taskRoleKey,
        roleName: roleNameFor(taskRoleKey, agentTeamId),
        agentId: source.agentId?.trim() || undefined,
        teamId: agentTeamId,
        model: source.agentModel.trim(),
        source: source.agentModelSource,
      });
    }
    if (source.reviewerModel?.trim()) {
      const reviewerTeamId =
        source.reviewerTeamId?.trim() || source.taskTeamId?.trim() || undefined;
      push({
        runId: source.runId,
        kind: "reviewer",
        roleKey: "reviewer",
        roleName: roleNameFor("reviewer", reviewerTeamId),
        agentId: source.reviewerAgentId?.trim() || undefined,
        teamId: reviewerTeamId,
        model: source.reviewerModel.trim(),
        source: source.reviewerModelSource,
      });
    }
  }
  return grouped;
}

/**
 * True when a run snapshot belongs to the exact resolved agent when recorded, otherwise to the
 * matching team/role scope (legacy runs without scope fall back to the role key).
 */
export function snapshotAppliesToAgent(
  snapshot: RoleRunSnapshot,
  roleKey: string | undefined,
  teamId: string | undefined,
  agentId?: string,
): boolean {
  if (!roleKey || snapshot.roleKey !== roleKey) return false;
  if (snapshot.agentId) return snapshot.agentId === agentId;
  if (snapshot.teamId) return snapshot.teamId === teamId;
  return true;
}

/**
 * True when an active model-availability pause applies to the given agent. The resolved agent
 * wins when recorded so another team/agent sharing the same role key is not marked affected.
 */
export function pauseAffectsAgent(
  pause: ModelAvailabilityPauseView,
  roleKey: string | undefined,
  teamId: string | undefined,
  agentId: string | undefined,
): boolean {
  if (pause.status === "resolved") return false;
  if (!roleKey || pause.role_key !== roleKey) return false;
  if (pause.agent_id) return pause.agent_id === agentId;
  if (pause.team_id) return pause.team_id === teamId;
  return true;
}

/**
 * Attributes a run snapshot to the exact project role row that resolved it: the matching
 * team-scoped role when present, otherwise the shared project role. The full role directory
 * prevents identical role keys in another team from showing
 * another team's run snapshot.
 */
export function snapshotAppliesToRole(
  snapshot: RoleRunSnapshot,
  role: { key: string; team_id?: string },
  roles: Array<{ key: string; team_id?: string }>,
): boolean {
  if (snapshot.roleKey !== role.key) return false;
  if (!snapshot.teamId) return true;
  const hasTeamRole = roles.some(
    (candidate) => candidate.key === snapshot.roleKey && candidate.team_id === snapshot.teamId,
  );
  if (hasTeamRole) {
    return role.team_id === snapshot.teamId;
  }
  return !role.team_id;
}

/**
 * Renders role-specific current-run model snapshots distinctly from the effective next-work model.
 * `scope="agent"` emits `data-agent-current-model*` attributes; `scope="role"` emits
 * `data-role-current-model*` attributes for settings role rows.
 */
export function RoleRunSnapshots({
  snapshots,
  scope,
  className,
}: {
  snapshots: RoleRunSnapshot[];
  scope: "agent" | "role";
  className?: string;
}) {
  const { t } = useHubI18n();
  if (snapshots.length === 0) return null;
  return (
    <div className={cn("grid gap-0.5 text-[11px] text-info", className)}>
      {snapshots.map((snapshot) => {
        const attrs =
          scope === "agent"
            ? {
                "data-agent-current-model": snapshot.model,
                "data-agent-current-model-kind": snapshot.kind,
                "data-agent-current-model-role": snapshot.roleKey,
                "data-agent-current-model-source": snapshot.source ?? "",
                "data-agent-current-model-run": snapshot.runId,
              }
            : {
                "data-role-current-model": snapshot.model,
                "data-role-current-model-kind": snapshot.kind,
                "data-role-current-model-role": snapshot.roleKey,
                "data-role-current-model-source": snapshot.source ?? "",
                "data-role-current-model-run": snapshot.runId,
              };
        return (
          <p
            key={`${snapshot.runId}:${snapshot.kind}:${snapshot.roleKey}`}
            className="min-w-0 [overflow-wrap:anywhere]"
            data-run-model-kind={snapshot.kind}
            {...attrs}
          >
            {t("models.currentRunModelRole", {
              role: snapshot.roleName,
              model: snapshot.model,
            })}
            {snapshot.source
              ? ` · ${t("models.runModelSource")}: ${sourceLabel(t, snapshot.source)}`
              : ""}
          </p>
        );
      })}
    </div>
  );
}

export function sourceLabel(t: HubTranslate, source?: string): string {
  switch (source) {
    case "escalation":
      return t("runs.escalation");
    case "agent":
      return t("models.source.agent");
    case "team_role":
      return t("models.source.team_role");
    case "project_role":
      return t("models.source.project_role");
    case "global_default":
      return t("models.source.global_default");
    case "worker_default":
      return t("models.source.worker_default");
    default:
      return source?.trim() ? source : t("models.source.worker_default");
  }
}

export function effectiveModelLabel(
  t: HubTranslate,
  item: {
    effective_model?: string;
    effective_model_name?: string;
    effective_variant?: string;
    effective_model_variant?: string;
    model?: string;
  },
): string {
  if (item.effective_model?.trim()) return item.effective_model.trim();
  if (item.effective_model_name?.trim()) {
    const variant = item.effective_variant ?? item.effective_model_variant;
    return variant ? `${item.effective_model_name.trim()}#${variant}` : item.effective_model_name.trim();
  }
  if (item.model?.trim()) return item.model.trim();
  return t("models.modelFallback");
}

export function effectiveVariant(
  item: {
    effective_variant?: string;
    effective_model_variant?: string;
    effective_model?: string;
    model?: string;
  },
): string | undefined {
  if (item.effective_variant?.trim()) return item.effective_variant.trim();
  if (item.effective_model_variant?.trim()) return item.effective_model_variant.trim();
  const full = item.effective_model ?? item.model;
  if (full && full.includes("#")) {
    const variant = full.slice(full.indexOf("#") + 1).trim();
    return variant || undefined;
  }
  return undefined;
}

export function ModelAvailabilityWarnings({
  items,
  className,
}: {
  items: ModelAvailabilityPauseView[];
  className?: string;
}) {
  const { t } = useHubI18n();
  if (items.length === 0) return null;
  return (
    <div
      role="alert"
      data-model-availability-warning="true"
      className={cn(
        "grid gap-1 [overflow-wrap:anywhere] rounded-sm border border-warning-border bg-warning-bg px-2 py-1.5 text-[11px] text-warning",
        className,
      )}
    >
      <p className="flex items-center gap-1 font-medium">
        <AlertTriangle className="size-3.5 shrink-0" aria-hidden="true" />
        {t("models.unavailable.title")}
      </p>
      <ul role="list" className="grid gap-1">
        {items.map((item) => {
          const role = item.role_name || item.role_key;
          const model = item.required_model ?? item.reviewer_model ?? "";
          const missing = item.reason.endsWith("_missing");
          return (
            <li
              key={item.id}
              data-model-warning-role={item.role_key}
              data-model-warning-worker={item.worker_name}
              data-model-warning-model={model}
              data-model-warning-reason={item.reason}
            >
              {missing
                ? t("models.unavailable.roleWorkerNoModel", {
                    role,
                    worker: item.worker_name,
                  })
                : t("models.unavailable.roleWorker", {
                    role,
                    worker: item.worker_name,
                    model: model || "—",
                  })}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

export function ModelSourceBadge({
  source,
  ...props
}: React.ComponentProps<typeof Badge> & { source?: string }) {
  const { t } = useHubI18n();
  return (
    <Badge variant="outline" data-model-source={source ?? "worker_default"} {...props}>
      {t("models.source")}: {sourceLabel(t, source)}
    </Badge>
  );
}

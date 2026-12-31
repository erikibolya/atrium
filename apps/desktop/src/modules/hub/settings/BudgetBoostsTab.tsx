import * as React from "react";
import { Plus, RefreshCw } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Select,
  Textarea,
} from "@atrium/ui";
import type { HubMessageKey } from "../catalog";
import { localizedError } from "../errors";
import { useHubI18n } from "../i18n";
import type {
  BoostView,
  BudgetLimitsView,
  HubApi,
  TeamView,
  TemporaryAgentBoostMode,
  TemporaryAgentBoostPreviewView,
  TemporaryAgentBoostStartInput,
  TemporaryAgentBoostView,
} from "../types";

export interface BudgetBoostsTabProps {
  api: HubApi;
  projectId: string;
  canManage: boolean;
}

function microsToInput(value?: number): string {
  if (value === undefined || value === null) return "";
  return String(value / 1_000_000);
}

function parseUsdMicros(raw: string): { ok: boolean; value: number | null } {
  const trimmed = raw.trim();
  if (!trimmed) return { ok: true, value: null };
  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed) || parsed < 0) return { ok: false, value: null };
  return { ok: true, value: Math.round(parsed * 1_000_000) };
}

function parseTokens(raw: string): { ok: boolean; value: number | null } {
  const trimmed = raw.trim();
  if (!trimmed) return { ok: true, value: null };
  if (!/^\d+$/.test(trimmed)) return { ok: false, value: null };
  const parsed = Number.parseInt(trimmed, 10);
  return Number.isFinite(parsed) ? { ok: true, value: parsed } : { ok: false, value: null };
}

// Start resolves omitted teams and claimable tasks again, so pin the reviewed recipients.
function reviewedInput(input: TemporaryAgentBoostStartInput, preview: TemporaryAgentBoostPreviewView) {
  const team_id = preview.team_id ?? input.team_id;
  if (!team_id || (input.team_id && team_id !== input.team_id) || preview.mode !== input.mode) {
    return null;
  }
  if (input.mode !== "taskset") return { ...input, team_id };

  const tasks = preview.task_ids;
  if (!tasks?.length || tasks.some(id => !id?.trim())) return null;
  if (input.task_ids && (
    input.task_ids.length !== tasks.length ||
    input.task_ids.some((id, index) => id.toLowerCase() !== tasks[index]?.toLowerCase())
  )) return null;

  const approved = { ...input, team_id, task_ids: [...tasks] };
  delete approved.snapshot_claimable_tasks;
  return approved;
}

export function BudgetBoostsTab({ api, projectId, canManage }: BudgetBoostsTabProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [budgets, setBudgets] = React.useState<BudgetLimitsView | null>(null);
  const [boosts, setBoosts] = React.useState<BoostView[]>([]);
  const [teams, setTeams] = React.useState<TeamView[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [error, setError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [pending, setPending] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<HubMessageKey | null>(null);

  const [projectLimit, setProjectLimit] = React.useState("");
  const [projectTokens, setProjectTokens] = React.useState("");
  const [dailyLimit, setDailyLimit] = React.useState("");
  const [dailyTokens, setDailyTokens] = React.useState("");
  const [budgetError, setBudgetError] = React.useState<string | null>(null);

  const [grantOpen, setGrantOpen] = React.useState(false);
  const [grantSlots, setGrantSlots] = React.useState("1");
  const [grantReason, setGrantReason] = React.useState("");
  const [grantTeam, setGrantTeam] = React.useState("");
  const [grantStarts, setGrantStarts] = React.useState("");
  const [grantExpires, setGrantExpires] = React.useState("");
  const [grantError, setGrantError] = React.useState<string | null>(null);

  const [revokeTarget, setRevokeTarget] = React.useState<BoostView | null>(null);
  const [revokeReason, setRevokeReason] = React.useState("");
  const [revokeError, setRevokeError] = React.useState<string | null>(null);

  const [agentBoosts, setAgentBoosts] = React.useState<TemporaryAgentBoostView[]>([]);
  const previewVersion = React.useRef(0);
  const [review, setReview] = React.useState<{
    version: number;
    preview: TemporaryAgentBoostPreviewView;
    input: TemporaryAgentBoostStartInput;
  } | null>(null);
  const agentBoostPreview = review?.preview;
  const [agentTeam, setAgentTeam] = React.useState("");
  const [agentBoostError, setAgentBoostError] = React.useState<unknown>(null);
  const [agentMode, setAgentMode] = React.useState<TemporaryAgentBoostMode>("duration");
  const [agentRole, setAgentRole] = React.useState("programmer");
  const [agentCount, setAgentCount] = React.useState("1");
  const [agentDuration, setAgentDuration] = React.useState("30");
  const [agentCeiling, setAgentCeiling] = React.useState("2");
  const [agentTaskIds, setAgentTaskIds] = React.useState("");

  const invalidatePreview = React.useCallback(() => {
    // Invalidate synchronously, including a second click before React commits.
    previewVersion.current++;
    setReview(null);
    setAgentBoostError(null);
    setPending(current => current === "preview-agent-boost" ? null : current);
  }, []);

  // ProjectSettingsDialog also remounts this tab on account/principal changes.
  React.useLayoutEffect(() => {
    invalidatePreview();
    setAgentTeam("");
    setAgentTaskIds("");
  }, [api, projectId, canManage, invalidatePreview]);

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    Promise.all([
      api.getBudgets(projectId),
      api.listBoosts(projectId),
      api.listTeams(projectId).catch(() => [] as TeamView[]),
      api.listTemporaryAgentBoosts(projectId).catch(() => ({
        project_id: projectId,
        active_agents: 0,
        boosts: [] as TemporaryAgentBoostView[],
      })),
    ])
      .then(([budgetView, boostItems, teamItems, agentBoostList]) => {
        if (cancelled) return;
        setBudgets(budgetView);
        setBoosts(boostItems);
        setTeams(teamItems);
        setAgentBoosts(agentBoostList.boosts);
        setProjectLimit(microsToInput(budgetView.project?.limit_micros));
        setProjectTokens(
          budgetView.project?.limit_tokens !== undefined
            ? String(budgetView.project.limit_tokens)
            : "",
        );
        setDailyLimit(microsToInput(budgetView.daily?.limit_micros));
        setDailyTokens(
          budgetView.daily?.limit_tokens !== undefined
            ? String(budgetView.daily.limit_tokens)
            : "",
        );
        setLoading(false);
      })
      .catch((caught: unknown) => {
        if (cancelled) return;
        setError(caught);
        setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, reloadKey]);

  React.useEffect(() => {
    setNotice(null);
    setActionError(null);
  }, [projectId]);

  const handleSaveBudgets = () => {
    if (!budgets || !canManage || pending) return;
    const projectMicros = parseUsdMicros(projectLimit);
    const projectTokenValue = parseTokens(projectTokens);
    const dailyMicros = parseUsdMicros(dailyLimit);
    const dailyTokenValue = parseTokens(dailyTokens);
    if (
      !projectMicros.ok ||
      !projectTokenValue.ok ||
      !dailyMicros.ok ||
      !dailyTokenValue.ok
    ) {
      setBudgetError(t("budgets.invalidNumber"));
      return;
    }
    setBudgetError(null);
    invalidatePreview();
    setPending("save-budgets");
    setActionError(null);
    setNotice(null);
    api
      .putBudgets(projectId, {
        project_limit_micros: projectMicros.value,
        project_limit_tokens: projectTokenValue.value,
        daily_limit_micros: dailyMicros.value,
        daily_limit_tokens: dailyTokenValue.value,
        task_limits: (budgets.tasks ?? []).map((entry) => ({
          task_id: entry.task_id,
          limit_micros: entry.limit_micros ?? null,
          limit_tokens: entry.limit_tokens ?? null,
        })),
        expected_revision: budgets.revision,
      })
      .then((saved) => {
        setBudgets(saved);
        setProjectLimit(microsToInput(saved.project?.limit_micros));
        setProjectTokens(
          saved.project?.limit_tokens !== undefined ? String(saved.project.limit_tokens) : "",
        );
        setDailyLimit(microsToInput(saved.daily?.limit_micros));
        setDailyTokens(
          saved.daily?.limit_tokens !== undefined ? String(saved.daily.limit_tokens) : "",
        );
        setNotice("budgets.saved");
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const openGrant = () => {
    setGrantSlots("1");
    setGrantReason("");
    setGrantTeam("");
    setGrantStarts("");
    setGrantExpires("");
    setGrantError(null);
    setGrantOpen(true);
  };

  const handleGrant = () => {
    if (!canManage || pending) return;
    const slots = Number.parseInt(grantSlots.trim(), 10);
    if (!/^\d+$/.test(grantSlots.trim()) || !Number.isFinite(slots) || slots < 1) {
      setGrantError(t("boosts.slotsInvalid"));
      return;
    }
    const startMs = Date.parse(grantStarts);
    const endMs = Date.parse(grantExpires);
    if (Number.isNaN(startMs) || Number.isNaN(endMs) || endMs <= startMs) {
      setGrantError(t("boosts.windowInvalid"));
      return;
    }
    setGrantError(null);
    setPending("grant-boost");
    setActionError(null);
    setNotice(null);
    api
      .createBoost(projectId, {
        slots,
        starts_at: new Date(startMs).toISOString(),
        expires_at: new Date(endMs).toISOString(),
        ...(grantReason.trim() ? { reason: grantReason.trim() } : {}),
        ...(grantTeam ? { team_id: grantTeam } : {}),
      })
      .then((created) => {
        setBoosts((previous) => [created, ...previous]);
        setGrantOpen(false);
        setNotice("boosts.granted");
      })
      .catch((caught: unknown) => setGrantError(localizedError(i18n, caught)))
      .finally(() => setPending(null));
  };

  const handleRevoke = () => {
    if (!revokeTarget || !canManage || pending) return;
    if (!revokeReason.trim()) {
      setRevokeError(t("boosts.reasonRequired"));
      return;
    }
    const target = revokeTarget;
    setRevokeError(null);
    setPending(`revoke-${target.id}`);
    setActionError(null);
    setNotice(null);
    api
      .revokeBoost(projectId, target.id, revokeReason.trim())
      .then((updated) => {
        setBoosts((previous) =>
          previous.map((boost) => (boost.id === updated.id ? updated : boost)),
        );
        setRevokeTarget(null);
        setRevokeReason("");
        setNotice("boosts.revoked");
      })
      .catch((caught: unknown) => setRevokeError(localizedError(i18n, caught)))
      .finally(() => setPending(null));
  };

  const teamLabel = (teamId?: string) => {
    if (!teamId) return t("boosts.noTeam");
    const found = teams.find((team) => team.id === teamId);
    return found?.name ?? teamId;
  };

  const agentBoostInput = (): TemporaryAgentBoostStartInput => {
    const minutes = Number.parseInt(agentDuration, 10);
    const count = Number.parseInt(agentCount, 10);
    const duration = Number.isFinite(minutes) && minutes > 0 ? minutes : 30;
    if (agentMode === "auto") {
      const ceiling = Number.parseInt(agentCeiling, 10);
      return {
        mode: "auto",
        duration_minutes: duration,
        ceiling: Number.isFinite(ceiling) && ceiling > 0 ? ceiling : 1,
      };
    }
    const roleKey = agentRole.trim() || "programmer";
    const agents = Number.isFinite(count) && count > 0 ? count : 1;
    if (agentMode === "taskset") {
      const taskIds = agentTaskIds
        .split(/[\s,]+/)
        .map((value) => value.trim())
        .filter(Boolean);
      return {
        mode: "taskset",
        roles: [{ role_key: roleKey, agents }],
        ...(taskIds.length > 0
          ? { task_ids: taskIds }
          : { snapshot_claimable_tasks: true }),
      };
    }
    return {
      mode: "duration",
      duration_minutes: duration,
      roles: [{ role_key: roleKey, agents }],
    };
  };

  const handlePreviewAgentBoost = () => {
    if (!canManage || pending) return;
    invalidatePreview();
    const version = previewVersion.current;
    const input = agentBoostInput();
    const teamId = agentTeam || teams.find(team => team.is_default && !team.archived_at)?.id;
    if (teamId) input.team_id = teamId;
    setNotice(null);
    setPending("preview-agent-boost");
    api
      .previewTemporaryAgentBoost(projectId, input)
      .then((preview) => {
        if (version !== previewVersion.current) return;
        const approved = reviewedInput(input, preview);
        if (preview.can_start && !approved) {
          const error = i18n.locale === "cs"
            ? "Nelze ověřit tým nebo úkoly. Zkontrolujte výběr a zopakujte náhled."
            : "Could not verify the team or tasks. Check the selection and preview again.";
          setReview({ version, input, preview: { ...preview, can_start: false, error } });
          return;
        }
        setReview({ version, preview, input: approved ?? input });
      })
      .catch((caught: unknown) => {
        if (version === previewVersion.current) setAgentBoostError(caught);
      })
      .finally(() => {
        if (version === previewVersion.current) setPending(null);
      });
  };

  const handleStartAgentBoost = () => {
    if (!canManage || pending || !review?.preview.can_start || review.version !== previewVersion.current) return;
    invalidatePreview();
    setNotice(null);
    setPending("start-agent-boost");
    api
      .startTemporaryAgentBoost(projectId, review.input)
      .then((response) => {
        setAgentBoosts((previous) => [
          response.boost,
          ...previous.filter((boost) => boost.id !== response.boost.id),
        ]);
        setNotice("agentBoosts.started");
      })
      .catch((caught: unknown) => setAgentBoostError(caught))
      .finally(() => setPending(null));
  };

  const handleStopAllAgentBoosts = () => {
    if (!canManage || pending) return;
    invalidatePreview();
    setNotice(null);
    setPending("stop-agent-boosts");
    api
      .stopAllTemporaryAgentBoosts(projectId)
      .then((response) => {
        setAgentBoosts(response.boosts);
        setNotice("agentBoosts.stopped");
      })
      .catch((caught: unknown) => setAgentBoostError(caught))
      .finally(() => setPending(null));
  };

  return (
    <div data-settings-tab="budgets" className="grid gap-4">
      {!canManage ? (
        <p className="rounded-sm border border-default bg-panel-raised px-2 py-1 text-xs text-secondary">
          {t("settings.managerOnly")}
        </p>
      ) : null}
      {notice ? (
        <p
          role="status"
          data-settings-notice={notice}
          className="rounded-sm border border-success-border bg-success-bg px-2 py-1 text-xs text-success"
        >
          {t(notice)}
        </p>
      ) : null}
      {actionError ? (
        <p
          role="alert"
          className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
        >
          {localizedError(i18n, actionError)}
        </p>
      ) : null}
      {loading && !budgets ? (
        <p role="status" className="rounded-md border border-subtle bg-panel p-3 text-xs text-secondary">
          {t("settings.loading")}
        </p>
      ) : null}
      {error ? (
        <div
          role="alert"
          className="flex items-center justify-between gap-2 rounded-md border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
        >
          <span>{localizedError(i18n, error)}</span>
          <Button variant="secondary" size="xs" onClick={() => setReloadKey((key) => key + 1)}>
            {t("settings.tryAgain")}
          </Button>
        </div>
      ) : null}

      {budgets ? (
        <section className="grid gap-2" aria-label={t("budgets.title")}>
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
              {t("budgets.title")}
            </h3>
            <Badge variant="outline">{t("budgets.currentRevision", { revision: budgets.revision })}</Badge>
            <span className="text-xs text-muted">{t("budgets.unlimitedHint")}</span>
            <Button
              variant="ghost"
              size="xs"
              className="ml-auto"
              onClick={() => {
                invalidatePreview();
                setReloadKey((key) => key + 1);
              }}
              disabled={loading}
            >
              <RefreshCw className="size-3" aria-hidden="true" />
              {t("common.refresh")}
            </Button>
          </div>
          <div className="grid gap-2 rounded-md border border-subtle bg-panel p-2 sm:grid-cols-2">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-budget-project-usd">
              {t("budgets.projectLimit")}
              <Input
                id="hub-budget-project-usd"
                inputMode="decimal"
                value={projectLimit}
                disabled={!canManage}
                onChange={(event) => setProjectLimit(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-budget-project-tokens">
              {t("budgets.projectTokens")}
              <Input
                id="hub-budget-project-tokens"
                inputMode="numeric"
                value={projectTokens}
                disabled={!canManage}
                onChange={(event) => setProjectTokens(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-budget-daily-usd">
              {t("budgets.dailyLimit")}
              <Input
                id="hub-budget-daily-usd"
                inputMode="decimal"
                value={dailyLimit}
                disabled={!canManage}
                onChange={(event) => setDailyLimit(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-budget-daily-tokens">
              {t("budgets.dailyTokens")}
              <Input
                id="hub-budget-daily-tokens"
                inputMode="numeric"
                value={dailyTokens}
                disabled={!canManage}
                onChange={(event) => setDailyTokens(event.target.value)}
              />
            </label>
          </div>
          {budgets.tasks.length > 0 ? (
            <p className="text-xs text-muted">{t("budgets.taskLimitsKept")}</p>
          ) : null}
          {budgetError ? (
            <p role="alert" className="text-xs text-danger">
              {budgetError}
            </p>
          ) : null}
          {canManage ? (
            <div>
              <Button
                variant="primary"
                size="xs"
                onClick={handleSaveBudgets}
                disabled={pending !== null}
                data-budgets-save="true"
              >
                {pending === "save-budgets" ? t("common.working") : t("budgets.save")}
              </Button>
            </div>
          ) : null}
        </section>
      ) : null}

      <section className="grid gap-2" aria-label={t("boosts.title")}>
        <div className="flex flex-wrap items-center gap-2">
          <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
            {t("boosts.title")}
          </h3>
          <Badge variant="outline" data-boost-count={boosts.length}>
            {i18n.formatNumber(boosts.length)}
          </Badge>
          {canManage ? (
            <Button variant="primary" size="xs" className="ml-auto" onClick={openGrant}>
              <Plus className="size-3" aria-hidden="true" />
              {t("boosts.new")}
            </Button>
          ) : null}
        </div>
        {boosts.length === 0 ? (
          <p className="rounded-md border border-dashed border-default bg-panel p-3 text-xs text-muted">
            {t("boosts.empty")}
          </p>
        ) : (
          <ul className="grid gap-2" role="list" aria-label={t("boosts.title")}>
            {boosts.map((boost) => (
              <li
                key={boost.id}
                data-boost-id={boost.id}
                data-boost-status={boost.status}
                className="grid gap-1 rounded-md border border-subtle bg-panel p-2 text-xs"
              >
                <div className="flex flex-wrap items-center gap-1.5">
                  <Badge
                    variant={
                      boost.status === "active"
                        ? "success"
                        : boost.status === "scheduled"
                          ? "info"
                          : boost.status === "revoked"
                            ? "danger"
                            : "neutral"
                    }
                  >
                    {t(`boosts.status.${boost.status}`)}
                  </Badge>
                  <span className="font-medium text-primary">
                    {t("boosts.slotsValue", {
                      slots: i18n.formatNumber(boost.slots),
                      effective: i18n.formatNumber(boost.effective_slots),
                    })}
                  </span>
                  <Badge variant="outline">{teamLabel(boost.team_id)}</Badge>
                  {canManage && (boost.status === "active" || boost.status === "scheduled") ? (
                    <Button
                      variant="danger"
                      size="xs"
                      className="ml-auto"
                      data-boost-action="revoke"
                      onClick={() => {
                        setRevokeTarget(boost);
                        setRevokeReason("");
                        setRevokeError(null);
                      }}
                    >
                      {t("boosts.revoke")}
                    </Button>
                  ) : null}
                </div>
                <p className="text-xs text-muted">
                  {t("boosts.window", {
                    start: i18n.formatDate(boost.starts_at),
                    end: i18n.formatDate(boost.expires_at),
                  })}
                </p>
                {boost.reason ? <p className="text-secondary">{boost.reason}</p> : null}
                {boost.revoke_reason ? (
                  <p className="text-danger">
                    {t("boosts.revokeReason")}: {boost.revoke_reason}
                  </p>
                ) : null}
              </li>
            ))}
          </ul>
        )}
      </section>

      <section
        className="grid gap-2"
        aria-label={t("agentBoosts.title")}
        data-agent-boosts="true"
      >
        <div className="flex flex-wrap items-center gap-2">
          <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
            {t("agentBoosts.title")}
          </h3>
          <Badge variant="outline" data-agent-boost-count={agentBoosts.length}>
            {i18n.formatNumber(agentBoosts.length)}
          </Badge>
          {canManage ? (
            <Button
              variant="danger"
              size="xs"
              className="ml-auto"
              data-agent-boost-action="stop-all"
              disabled={pending !== null || !agentBoosts.some((boost) => boost.status === "active")}
              onClick={handleStopAllAgentBoosts}
            >
              {t("agentBoosts.stopAll")}
            </Button>
          ) : null}
        </div>
        <div className="grid gap-2 rounded-md border border-subtle bg-panel p-2 sm:grid-cols-3"
          onChangeCapture={invalidatePreview}>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-boost-mode">
            {t("agentBoosts.mode")}
            <Select
              id="hub-agent-boost-mode"
              value={agentMode}
              disabled={!canManage}
              onChange={(event) => setAgentMode(event.target.value as TemporaryAgentBoostMode)}
            >
              <option value="duration">{t("agentBoosts.mode.duration")}</option>
              <option value="taskset">{t("agentBoosts.mode.taskset")}</option>
              <option value="auto">{t("agentBoosts.mode.auto")}</option>
            </Select>
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-boost-team">
            {t("agents.team")}
            <Select id="hub-agent-boost-team" value={agentTeam} disabled={!canManage}
              onChange={(event) => setAgentTeam(event.target.value)}>
              <option value="">{t("teams.default")}</option>
              {teams.filter(team => !team.archived_at).map(team => (
                <option key={team.id} value={team.id}>{team.name}</option>
              ))}
            </Select>
          </label>
          {agentMode !== "auto" ? (
            <>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-boost-role">
                {t("agentBoosts.role")}
                <Input
                  id="hub-agent-boost-role"
                  value={agentRole}
                  disabled={!canManage}
                  onChange={(event) => setAgentRole(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-boost-count">
                {t("agentBoosts.count")}
                <Input
                  id="hub-agent-boost-count"
                  inputMode="numeric"
                  value={agentCount}
                  disabled={!canManage}
                  onChange={(event) => setAgentCount(event.target.value)}
                />
              </label>
            </>
          ) : (
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-boost-ceiling">
              {t("agentBoosts.ceiling")}
              <Input
                id="hub-agent-boost-ceiling"
                inputMode="numeric"
                value={agentCeiling}
                disabled={!canManage}
                onChange={(event) => setAgentCeiling(event.target.value)}
              />
            </label>
          )}
          {agentMode === "taskset" ? (
            <label className="grid gap-1 text-xs text-secondary sm:col-span-2" htmlFor="hub-agent-boost-tasks">
              {t("agentBoosts.taskIds")}
              <Input
                id="hub-agent-boost-tasks"
                placeholder={t("agentBoosts.taskIdsPlaceholder")}
                value={agentTaskIds}
                disabled={!canManage}
                onChange={(event) => setAgentTaskIds(event.target.value)}
              />
            </label>
          ) : (
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-boost-minutes">
              {t("agentBoosts.minutes")}
              <Input
                id="hub-agent-boost-minutes"
                inputMode="numeric"
                value={agentDuration}
                disabled={!canManage}
                onChange={(event) => setAgentDuration(event.target.value)}
              />
            </label>
          )}
          <div className="flex flex-wrap items-end gap-1.5 sm:col-span-3">
            {canManage ? (
              <>
                <Button
                  variant="secondary"
                  size="xs"
                  data-agent-boost-action="preview"
                  disabled={loading || pending !== null}
                  onClick={handlePreviewAgentBoost}
                >
                  {pending === "preview-agent-boost" ? t("common.working") : t("agentBoosts.preview")}
                </Button>
                <Button
                  variant="primary"
                  size="xs"
                  data-agent-boost-action="start"
                  disabled={pending !== null || !agentBoostPreview?.can_start}
                  onClick={handleStartAgentBoost}
                >
                  {pending === "start-agent-boost" ? t("common.working") : t("agentBoosts.start")}
                </Button>
              </>
            ) : null}
            {agentBoostError ? (
              <p role="alert" className="text-xs text-danger">
                {localizedError(i18n, agentBoostError)}
              </p>
            ) : null}
            {canManage && !pending && !agentBoostPreview && !agentBoostError ? (
              <p className="text-xs text-muted">
                {i18n.locale === "cs"
                  ? "Před spuštěním zkontrolujte náhled aktuálního nastavení."
                  : "Preview the current settings before starting."}
              </p>
            ) : null}
          </div>
          {agentBoostPreview ? (
            <div
              data-agent-boost-preview="true"
              data-can-start={agentBoostPreview.can_start ? "true" : "false"}
              className="grid gap-1 rounded-sm border border-subtle bg-panel-raised p-2 text-xs text-secondary sm:col-span-3"
            >
              <p className="text-primary">
                {t("agentBoosts.previewSummary", {
                  granted: i18n.formatNumber(agentBoostPreview.granted_agents),
                  requested: i18n.formatNumber(agentBoostPreview.requested_agents),
                  available: i18n.formatNumber(agentBoostPreview.worker_available_slots),
                })}
              </p>
              {review?.input.team_id ? <p>{t("agents.team")}: {teamLabel(review.input.team_id)}</p> : null}
              {agentBoostPreview.task_ids?.length ? (
                <p className="max-h-24 overflow-auto break-all">
                  {t("agentBoosts.taskIds")}: {agentBoostPreview.task_ids.join(", ")}
                </p>
              ) : null}
              {agentBoostPreview.fair_share_limit !== undefined ? (
                <p>
                  {t("agentBoosts.fairShare", {
                    limit: i18n.formatNumber(agentBoostPreview.fair_share_limit),
                  })}
                </p>
              ) : null}
              {agentBoostPreview.role_mix.length > 0 ? (
                <p>
                  {agentBoostPreview.role_mix
                    .map((role) => `${role.role_key} ×${role.agents}`)
                    .join(" · ")}
                </p>
              ) : null}
              {agentBoostPreview.warning ? (
                <p className="text-warning">{agentBoostPreview.warning}</p>
              ) : null}
              {agentBoostPreview.error ? (
                <p role="alert" className="text-danger">{agentBoostPreview.error}</p>
              ) : null}
            </div>
          ) : null}
        </div>
        {agentBoosts.length === 0 ? (
          <p className="rounded-md border border-dashed border-default bg-panel p-3 text-xs text-muted">
            {t("agentBoosts.empty")}
          </p>
        ) : (
          <ul className="grid gap-2" role="list" aria-label={t("agentBoosts.title")}>
            {agentBoosts.map((boost) => (
              <li
                key={boost.id}
                data-agent-boost-id={boost.id}
                data-agent-boost-status={boost.status}
                className="grid gap-1 rounded-md border border-subtle bg-panel p-2 text-xs"
              >
                <div className="flex flex-wrap items-center gap-1.5">
                  <Badge variant={boost.status === "active" ? "success" : "neutral"}>
                    {t(`agentBoosts.status.${boost.status}` as HubMessageKey)}
                  </Badge>
                  <Badge variant="outline">
                    {t(`agentBoosts.mode.${boost.mode}` as HubMessageKey)}
                  </Badge>
                  <span className="font-medium text-primary">
                    {t("agentBoosts.grantedValue", {
                      granted: i18n.formatNumber(boost.granted_agents),
                      requested: i18n.formatNumber(boost.requested_agents),
                    })}
                  </span>
                  {boost.ceiling !== undefined ? (
                    <span className="text-muted">
                      {t("agentBoosts.ceilingValue", {
                        ceiling: i18n.formatNumber(boost.ceiling),
                      })}
                    </span>
                  ) : null}
                </div>
                {boost.roles.length > 0 ? (
                  <p className="text-secondary">
                    {boost.roles
                      .map((role) => `${role.role_key} ×${role.agents}`)
                      .join(" · ")}
                  </p>
                ) : null}
                {boost.expires_at ? (
                  <p className="text-xs text-muted">
                    {t("agentBoosts.expires", {
                      time: i18n.formatDate(boost.expires_at),
                    })}
                  </p>
                ) : null}
                {boost.warning ? <p className="text-warning">{boost.warning}</p> : null}
                {boost.agents && boost.agents.length > 0 ? (
                  <p className="text-xs text-muted">
                    {boost.agents.map((agent) => agent.name).join(" · ")}
                  </p>
                ) : null}
              </li>
            ))}
          </ul>
        )}
      </section>

      <Dialog open={grantOpen} onOpenChange={setGrantOpen}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("boosts.grantTitle")}</DialogTitle>
            <DialogDescription>{t("boosts.title")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-boost-slots">
              {t("boosts.slots")}
              <Input
                id="hub-boost-slots"
                inputMode="numeric"
                value={grantSlots}
                onChange={(event) => setGrantSlots(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-boost-team">
              {t("boosts.team")}
              <Select
                id="hub-boost-team"
                value={grantTeam}
                onChange={(event) => setGrantTeam(event.target.value)}
              >
                <option value="">{t("boosts.noTeam")}</option>
                {teams
                  .filter((team) => !team.archived_at)
                  .map((team) => (
                    <option key={team.id} value={team.id}>
                      {team.name}
                    </option>
                  ))}
              </Select>
            </label>
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-boost-starts">
                {t("boosts.startsAt")}
                <Input
                  id="hub-boost-starts"
                  type="datetime-local"
                  value={grantStarts}
                  onChange={(event) => setGrantStarts(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-boost-expires">
                {t("boosts.expiresAt")}
                <Input
                  id="hub-boost-expires"
                  type="datetime-local"
                  value={grantExpires}
                  onChange={(event) => setGrantExpires(event.target.value)}
                />
              </label>
            </div>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-boost-reason">
              {t("boosts.reason")}
              <Textarea
                id="hub-boost-reason"
                rows={2}
                value={grantReason}
                onChange={(event) => setGrantReason(event.target.value)}
              />
            </label>
            {grantError ? (
              <p role="alert" className="text-xs text-danger">
                {grantError}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setGrantOpen(false)} disabled={pending !== null}>
              {t("common.cancel")}
            </Button>
            <Button variant="primary" onClick={handleGrant} disabled={pending !== null}>
              {pending === "grant-boost" ? t("common.working") : t("boosts.grant")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={revokeTarget !== null}
        onOpenChange={(open) => {
          if (!open) {
            setRevokeTarget(null);
            setRevokeReason("");
            setRevokeError(null);
          }
        }}
      >
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("boosts.revokeTitle")}</DialogTitle>
            <DialogDescription>{revokeTarget ? teamLabel(revokeTarget.team_id) : ""}</DialogDescription>
          </DialogHeader>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-boost-revoke-reason">
            {t("boosts.revokeReason")}
            <Textarea
              id="hub-boost-revoke-reason"
              rows={3}
              value={revokeReason}
              onChange={(event) => setRevokeReason(event.target.value)}
            />
          </label>
          {revokeError ? (
            <p role="alert" className="text-xs text-danger">
              {revokeError}
            </p>
          ) : null}
          <DialogFooter>
            <Button variant="secondary" onClick={() => setRevokeTarget(null)} disabled={pending !== null}>
              {t("common.cancel")}
            </Button>
            <Button variant="danger" onClick={handleRevoke} disabled={pending !== null}>
              {pending?.startsWith("revoke-") ? t("common.working") : t("boosts.revokeConfirm")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}

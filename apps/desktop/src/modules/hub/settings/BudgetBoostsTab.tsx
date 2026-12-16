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

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    Promise.all([
      api.getBudgets(projectId),
      api.listBoosts(projectId),
      api.listTeams(projectId).catch(() => [] as TeamView[]),
    ])
      .then(([budgetView, boostItems, teamItems]) => {
        if (cancelled) return;
        setBudgets(budgetView);
        setBoosts(boostItems);
        setTeams(teamItems);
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
            <span className="text-[11px] text-muted">{t("budgets.unlimitedHint")}</span>
            <Button
              variant="ghost"
              size="xs"
              className="ml-auto"
              onClick={() => setReloadKey((key) => key + 1)}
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
            <p className="text-[11px] text-muted">{t("budgets.taskLimitsKept")}</p>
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
                <p className="text-[11px] text-muted">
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

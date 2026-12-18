import * as React from "react";
import {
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
import { localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import type {
  AuditCreationMode,
  AuditFindingSeverity,
  AuditRequestStartInput,
  AuditRequestView,
  AuditScopeKind,
  HubApi,
} from "./types";

const SCOPES: AuditScopeKind[] = ["code", "docs", "all"];
const MODES: AuditCreationMode[] = ["report_only", "auto_create"];
const SEVERITIES: AuditFindingSeverity[] = ["critical", "high", "medium", "low", "info"];
const MAX_BUDGET_USD = 1_000_000;

function parseBudgetMicros(raw: string): { ok: boolean; value?: number } {
  const trimmed = raw.trim();
  if (!trimmed) return { ok: true };
  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed) || parsed < 0 || parsed > MAX_BUDGET_USD) {
    return { ok: false };
  }
  return { ok: true, value: Math.round(parsed * 1_000_000) };
}

export interface AuditRequestDialogProps {
  api: HubApi;
  projectId: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCreated?: (request: AuditRequestView) => void;
}

export function AuditRequestDialog({
  api,
  projectId,
  open,
  onOpenChange,
  onCreated,
}: AuditRequestDialogProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [scope, setScope] = React.useState<AuditScopeKind>("code");
  const [mode, setMode] = React.useState<AuditCreationMode>("report_only");
  const [threshold, setThreshold] = React.useState<AuditFindingSeverity>("high");
  const [maxAuto, setMaxAuto] = React.useState("8");
  const [budget, setBudget] = React.useState("");
  const [focusNote, setFocusNote] = React.useState("");
  const [localError, setLocalError] = React.useState<string | null>(null);
  const [createError, setCreateError] = React.useState<unknown>(null);
  const [creating, setCreating] = React.useState(false);

  const reset = React.useCallback(() => {
    setScope("code");
    setMode("report_only");
    setThreshold("high");
    setMaxAuto("8");
    setBudget("");
    setFocusNote("");
    setLocalError(null);
    setCreateError(null);
  }, []);

  React.useEffect(() => {
    if (open) {
      reset();
      setCreating(false);
    }
  }, [open, reset]);

  const handleCreate = () => {
    if (creating) return;
    setLocalError(null);
    setCreateError(null);
    const maxTrimmed = maxAuto.trim();
    const maxParsed = Number.parseInt(maxTrimmed, 10);
    if (
      !/^\d+$/.test(maxTrimmed) ||
      !Number.isFinite(maxParsed) ||
      maxParsed < 1 ||
      maxParsed > 20
    ) {
      setLocalError(t("audits.invalidMaxAuto"));
      return;
    }
    const budgetParsed = parseBudgetMicros(budget);
    if (!budgetParsed.ok) {
      setLocalError(t("audits.invalidBudget"));
      return;
    }
    const input: AuditRequestStartInput = {
      scope,
      mode,
      auto_threshold: threshold,
      auto_max_tasks: maxParsed,
      ...(budgetParsed.value !== undefined ? { budget_micros: budgetParsed.value } : {}),
      ...(focusNote.trim() ? { focus_note: focusNote.trim() } : {}),
    };
    setCreating(true);
    api
      .createAuditRequest(projectId, input)
      .then((created) => {
        onOpenChange(false);
        reset();
        onCreated?.(created);
      })
      .catch((caught: unknown) => setCreateError(caught))
      .finally(() => setCreating(false));
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-xl" data-audit-request-dialog="true">
        <DialogHeader>
          <DialogTitle>{t("audits.requestDialogTitle")}</DialogTitle>
          <DialogDescription>{t("audits.requestDialogHint")}</DialogDescription>
        </DialogHeader>
        <div className="grid gap-2 sm:grid-cols-2">
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-audit-request-scope">
            {t("audits.requestScope")}
            <Select
              id="hub-audit-request-scope"
              data-testid="hub-audit-request-scope"
              value={scope}
              onChange={(event) => setScope(event.target.value as AuditScopeKind)}
            >
              {SCOPES.map((item) => (
                <option key={item} value={item}>
                  {t(`audits.scope.${item}`)}
                </option>
              ))}
            </Select>
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-audit-request-mode">
            {t("audits.requestMode")}
            <Select
              id="hub-audit-request-mode"
              data-testid="hub-audit-request-mode"
              value={mode}
              onChange={(event) => setMode(event.target.value as AuditCreationMode)}
            >
              {MODES.map((item) => (
                <option key={item} value={item}>
                  {t(`audits.mode.${item}`)}
                </option>
              ))}
            </Select>
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-audit-request-threshold">
            {t("audits.requestThreshold")}
            <Select
              id="hub-audit-request-threshold"
              data-testid="hub-audit-request-threshold"
              value={threshold}
              onChange={(event) => setThreshold(event.target.value as AuditFindingSeverity)}
            >
              {SEVERITIES.map((item) => (
                <option key={item} value={item}>
                  {t(`audits.severity.${item}`)}
                </option>
              ))}
            </Select>
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-audit-request-max-auto">
            {t("audits.requestMaxAuto")}
            <Input
              id="hub-audit-request-max-auto"
              data-testid="hub-audit-request-max-auto"
              type="number"
              min={1}
              max={20}
              step={1}
              value={maxAuto}
              onChange={(event) => setMaxAuto(event.target.value)}
            />
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-audit-request-budget">
            {t("audits.requestBudget")}
            <Input
              id="hub-audit-request-budget"
              data-testid="hub-audit-request-budget"
              type="number"
              min={0}
              step="0.01"
              value={budget}
              onChange={(event) => setBudget(event.target.value)}
            />
          </label>
          <label
            className="grid gap-1 text-xs text-secondary sm:col-span-2"
            htmlFor="hub-audit-request-focus"
          >
            {t("audits.requestFocus")}
            <Textarea
              id="hub-audit-request-focus"
              data-testid="hub-audit-request-focus"
              rows={4}
              maxLength={2000}
              placeholder={t("audits.requestFocusPlaceholder")}
              value={focusNote}
              onChange={(event) => setFocusNote(event.target.value)}
            />
          </label>
          {localError ? (
            <p
              role="alert"
              data-testid="hub-audit-request-local-error"
              className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger sm:col-span-2"
            >
              {localError}
            </p>
          ) : null}
          {createError ? (
            <p
              role="alert"
              className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger sm:col-span-2"
            >
              {localizedError(i18n, createError)}
            </p>
          ) : null}
        </div>
        <DialogFooter>
          <Button variant="secondary" onClick={() => onOpenChange(false)} disabled={creating}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="primary"
            data-testid="hub-audit-request-submit"
            onClick={handleCreate}
            disabled={creating}
          >
            {creating ? t("common.working") : t("audits.requestCreate")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

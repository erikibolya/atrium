import * as React from "react";
import { Plus, RefreshCw, Trash2 } from "lucide-react";
import { Badge, Button, Input } from "@atrium/ui";
import type { HubMessageKey } from "../catalog";
import { localizedError } from "../errors";
import { useHubI18n } from "../i18n";
import type { HubApi, ProjectScheduleView } from "../types";

const DAYS = [1, 2, 3, 4, 5, 6, 7] as const;
const TIME_RE = /^([01]\d|2[0-3]):[0-5]\d$/;
const MAX_WINDOWS = 14;
const TIMEZONES = ["UTC", "Europe/Prague", "Europe/London", "America/New_York", "Asia/Tokyo"];

interface WindowDraft {
  days: number[];
  start: string;
  end: string;
}

function maskFromDays(days: number[]): number {
  return days.reduce((mask, day) => mask | (1 << (day - 1)), 0);
}

function daysFromMask(mask: number): number[] {
  const days: number[] = [];
  for (let bit = 0; bit < 7; bit += 1) {
    if (mask & (1 << bit)) days.push(bit + 1);
  }
  return days;
}

function toLocalInput(iso?: string): string {
  if (!iso) return "";
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return "";
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${parsed.getFullYear()}-${pad(parsed.getMonth() + 1)}-${pad(parsed.getDate())}T${pad(parsed.getHours())}:${pad(parsed.getMinutes())}`;
}

export interface WorkingHoursTabProps {
  api: HubApi;
  projectId: string;
  canManage: boolean;
}

export function WorkingHoursTab({ api, projectId, canManage }: WorkingHoursTabProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [schedule, setSchedule] = React.useState<ProjectScheduleView | null>(null);
  const [loading, setLoading] = React.useState(true);
  const [error, setError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [pending, setPending] = React.useState(false);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<HubMessageKey | null>(null);
  const [validationError, setValidationError] = React.useState<string | null>(null);

  const [enabled, setEnabled] = React.useState(false);
  const [timezone, setTimezone] = React.useState("UTC");
  const [windows, setWindows] = React.useState<WindowDraft[]>([]);
  const [manualOverride, setManualOverride] = React.useState("");

  const applySchedule = React.useCallback((view: ProjectScheduleView) => {
    setEnabled(view.enabled);
    setTimezone(view.timezone || "UTC");
    setWindows(
      (view.windows ?? []).map((window) => ({
        days:
          window.days && window.days.length > 0
            ? [...window.days].sort((a, b) => a - b)
            : daysFromMask(window.day_mask ?? 0),
        start: window.start,
        end: window.end,
      })),
    );
    setManualOverride(toLocalInput(view.manual_override_until));
  }, []);

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    api
      .getSchedule(projectId)
      .then((view) => {
        if (cancelled) return;
        setSchedule(view);
        applySchedule(view);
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
  }, [api, projectId, reloadKey, applySchedule]);

  React.useEffect(() => {
    setNotice(null);
    setActionError(null);
    setValidationError(null);
  }, [projectId]);

  const updateWindow = (index: number, patch: Partial<WindowDraft>) => {
    setWindows((previous) =>
      previous.map((window, windowIndex) =>
        windowIndex === index ? { ...window, ...patch } : window,
      ),
    );
  };

  const toggleDay = (index: number, day: number) => {
    setWindows((previous) =>
      previous.map((window, windowIndex) => {
        if (windowIndex !== index) return window;
        const has = window.days.includes(day);
        const days = has
          ? window.days.filter((value) => value !== day)
          : [...window.days, day].sort((a, b) => a - b);
        return { ...window, days };
      }),
    );
  };

  const addWindow = () => {
    setWindows((previous) => [
      ...previous,
      { days: [1, 2, 3, 4, 5], start: "09:00", end: "17:00" },
    ]);
  };

  const removeWindow = (index: number) => {
    setWindows((previous) => previous.filter((_window, windowIndex) => windowIndex !== index));
  };

  const validate = (): string | null => {
    if (!timezone.trim()) return t("schedule.requiredTimezone");
    if (enabled && windows.length === 0) return t("schedule.windowsRequired");
    if (windows.length > MAX_WINDOWS) return t("schedule.tooManyWindows");
    for (const window of windows) {
      if (window.days.length === 0) return t("schedule.windowDaysRequired");
      if (!TIME_RE.test(window.start.trim()) || !TIME_RE.test(window.end.trim())) {
        return t("schedule.windowTimeInvalid");
      }
      if (window.start.trim() >= window.end.trim()) {
        return t("schedule.windowRange");
      }
    }
    if (manualOverride) {
      const parsed = Date.parse(manualOverride);
      if (Number.isNaN(parsed)) return t("schedule.windowTimeInvalid");
    }
    return null;
  };

  const handleSave = () => {
    if (!schedule || !canManage || pending) return;
    const invalid = validate();
    if (invalid) {
      setValidationError(invalid);
      return;
    }
    setValidationError(null);
    setPending(true);
    setActionError(null);
    setNotice(null);
    const overrideIso = manualOverride
      ? new Date(Date.parse(manualOverride)).toISOString()
      : null;
    api
      .putSchedule(projectId, {
        enabled,
        timezone: timezone.trim(),
        windows: windows.map((window) => {
          const days = [...window.days].sort((a, b) => a - b);
          return {
            days,
            day_mask: maskFromDays(days),
            start: window.start.trim(),
            end: window.end.trim(),
          };
        }),
        finish_in_progress: true,
        manual_override_until: overrideIso,
        expected_revision: schedule.revision,
      })
      .then((saved) => {
        setSchedule(saved);
        applySchedule(saved);
        setNotice("schedule.saved");
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(false));
  };

  return (
    <div data-settings-tab="schedule" className="grid gap-3">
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
      {loading && !schedule ? (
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

      {schedule ? (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
              {t("schedule.title")}
            </h3>
            <Badge variant={schedule.is_open_now ? "success" : "warning"} data-schedule-open={schedule.is_open_now ? "true" : "false"}>
              {schedule.is_open_now ? t("schedule.openNow") : t("schedule.closedNow")}
            </Badge>
            <Badge variant="outline">{t("schedule.revision", { revision: schedule.revision })}</Badge>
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
          {!schedule.enabled ? (
            <p className="text-[11px] text-muted">{t("schedule.defaultNote")}</p>
          ) : null}
          <div className="grid gap-2 rounded-md border border-subtle bg-panel p-2">
            <label className="flex items-center gap-2 text-xs text-secondary">
              <input
                id="hub-schedule-enabled"
                type="checkbox"
                checked={enabled}
                disabled={!canManage}
                onChange={(event) => setEnabled(event.target.checked)}
                className="size-3.5 accent-[var(--atrium-brand)]"
              />
              {t("schedule.enabled")}
            </label>
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-schedule-timezone">
                {t("schedule.timezone")}
                <Input
                  id="hub-schedule-timezone"
                  list="hub-schedule-timezones"
                  value={timezone}
                  disabled={!canManage}
                  onChange={(event) => setTimezone(event.target.value)}
                />
                <datalist id="hub-schedule-timezones">
                  {TIMEZONES.map((zone) => (
                    <option key={zone} value={zone} />
                  ))}
                </datalist>
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-schedule-override">
                {t("schedule.manualOverride")}
                <Input
                  id="hub-schedule-override"
                  type="datetime-local"
                  value={manualOverride}
                  disabled={!canManage}
                  onChange={(event) => setManualOverride(event.target.value)}
                />
              </label>
            </div>
            <div className="grid gap-1">
              <label className="flex items-center gap-2 text-xs text-secondary">
                <input
                  type="checkbox"
                  checked
                  disabled
                  aria-label={t("schedule.finishInProgress")}
                  className="size-3.5 accent-[var(--atrium-brand)]"
                />
                {t("schedule.finishInProgress")}
              </label>
              <p className="text-[11px] text-muted">{t("schedule.finishHint")}</p>
            </div>
          </div>

          <div className="grid gap-2">
            <div className="flex items-center gap-2">
              <h4 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                {t("schedule.windows")}
              </h4>
              {canManage ? (
                <Button
                  variant="secondary"
                  size="xs"
                  className="ml-auto"
                  onClick={addWindow}
                  disabled={windows.length >= MAX_WINDOWS}
                  data-schedule-add-window="true"
                >
                  <Plus className="size-3" aria-hidden="true" />
                  {t("schedule.addWindow")}
                </Button>
              ) : null}
            </div>
            {windows.length === 0 ? (
              <p className="rounded-md border border-dashed border-default bg-panel p-3 text-xs text-muted">
                {t("schedule.windows")}: 0
              </p>
            ) : (
              <ul className="grid gap-2" role="list" aria-label={t("schedule.windows")}>
                {windows.map((window, index) => {
                  const dayMask = maskFromDays(window.days);
                  return (
                    <li
                      key={index}
                      data-schedule-window={index}
                      data-day-mask={dayMask}
                      className="grid gap-2 rounded-md border border-subtle bg-panel p-2"
                    >
                      <fieldset className="flex flex-wrap items-center gap-2">
                        <legend className="sr-only">{t("schedule.days")}</legend>
                        {DAYS.map((day) => (
                          <label
                            key={day}
                            className="inline-flex items-center gap-1 text-xs text-secondary"
                            htmlFor={`hub-schedule-window-${index}-day-${day}`}
                          >
                            <input
                              id={`hub-schedule-window-${index}-day-${day}`}
                              type="checkbox"
                              checked={window.days.includes(day)}
                              disabled={!canManage}
                              onChange={() => toggleDay(index, day)}
                              className="size-3.5 accent-[var(--atrium-brand)]"
                            />
                            {t(`schedule.day.${day}`)}
                          </label>
                        ))}
                      </fieldset>
                      <div className="flex flex-wrap items-end gap-2">
                        <label
                          className="grid gap-1 text-xs text-secondary"
                          htmlFor={`hub-schedule-window-${index}-start`}
                        >
                          {t("schedule.start")}
                          <Input
                            id={`hub-schedule-window-${index}-start`}
                            placeholder="09:00"
                            value={window.start}
                            disabled={!canManage}
                            onChange={(event) =>
                              updateWindow(index, { start: event.target.value })
                            }
                          />
                        </label>
                        <label
                          className="grid gap-1 text-xs text-secondary"
                          htmlFor={`hub-schedule-window-${index}-end`}
                        >
                          {t("schedule.end")}
                          <Input
                            id={`hub-schedule-window-${index}-end`}
                            placeholder="17:00"
                            value={window.end}
                            disabled={!canManage}
                            onChange={(event) =>
                              updateWindow(index, { end: event.target.value })
                            }
                          />
                        </label>
                        <span className="pb-1 font-mono text-[10px] text-muted" data-window-day-mask={dayMask}>
                          {dayMask}
                        </span>
                        {canManage ? (
                          <Button
                            variant="ghost"
                            size="xs"
                            className="text-danger"
                            onClick={() => removeWindow(index)}
                            aria-label={`${t("schedule.removeWindow")} ${index + 1}`}
                          >
                            <Trash2 className="size-3" aria-hidden="true" />
                            {t("schedule.removeWindow")}
                          </Button>
                        ) : null}
                      </div>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
          {validationError ? (
            <p role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger">
              {validationError}
            </p>
          ) : null}
          {canManage ? (
            <div>
              <Button
                variant="primary"
                size="xs"
                onClick={handleSave}
                disabled={pending}
                data-schedule-save="true"
              >
                {pending ? t("common.working") : t("schedule.save")}
              </Button>
            </div>
          ) : null}
        </>
      ) : null}
    </div>
  );
}

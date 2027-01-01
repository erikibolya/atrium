import * as React from "react";
import { Plus, RefreshCw, Timer } from "lucide-react";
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
import type { HubMessageKey, TranslateParams } from "./catalog";
import { blocksResubmission, isNetworkError, isRevokedError, localizedError, requireResponseMatch } from "./errors";
import { HubApiError } from "./types";
import { useHubI18n } from "./i18n";
import { FeatureVerification } from "./VerifyResult";
import type { HubPermissions } from "./permissions";
import type {
  AutonomyCadence,
  AutonomyDecisionView,
  AutonomyFeatureDecision,
  AutonomyFeaturePage,
  AutonomyFeatureView,
  AutonomyProposalView,
  AutonomyReportView,
  AutonomyScheduleView,
  AutonomySessionView,
  HubApi,
} from "./types";

const DAYS = [1, 2, 3, 4, 5, 6, 7] as const;
const DAY_KEYS: Record<number, HubMessageKey> = {
  1: "schedule.day.1",
  2: "schedule.day.2",
  3: "schedule.day.3",
  4: "schedule.day.4",
  5: "schedule.day.5",
  6: "schedule.day.6",
  7: "schedule.day.7",
};
const TIME_RE = /^([01]\d|2[0-3]):[0-5]\d$/;
const TERMINAL_SESSION_STATES = new Set(["completed", "stopped", "failed", "skipped", "cancelled", "expired"]);

export interface AutonomyPanelProps {
  api: HubApi;
  projectId: string;
  reviewPolicy: "human_approval" | "full_autonomy";
  permissions: HubPermissions;
  onSelectTask?: (taskId: string) => void;
}

interface Notice {
  key: HubMessageKey;
  params?: TranslateParams;
}

interface ScheduleFormState {
  name: string;
  cadence: AutonomyCadence;
  timezone: string;
  startsAt: string;
  localTime: string;
  days: number[];
  intervalMinutes: string;
  durationMinutes: string;
  budgetCapUsd: string;
  maxProposals: string;
  enabled: boolean;
}

const EMPTY_SCHEDULE_FORM: ScheduleFormState = {
  name: "",
  cadence: "once",
  timezone: "UTC",
  startsAt: "",
  localTime: "09:00",
  days: [1],
  intervalMinutes: "60",
  durationMinutes: "30",
  budgetCapUsd: "1",
  maxProposals: "3",
  enabled: false,
};

function parseUsdMicros(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed) || parsed < 0) return null;
  return Math.round(parsed * 1_000_000);
}

function parseInteger(raw: string): number | null {
  const trimmed = raw.trim();
  if (!/^-?\d+$/.test(trimmed)) return null;
  const parsed = Number.parseInt(trimmed, 10);
  return Number.isFinite(parsed) ? parsed : null;
}

function toIsoOrNull(raw: string): string | null {
  const parsed = Date.parse(raw.trim());
  if (Number.isNaN(parsed)) return null;
  return new Date(parsed).toISOString();
}

function checkFeaturePage(
  page: AutonomyFeaturePage,
  sessionId: string,
  existing: AutonomyFeatureView[],
  cursors: ReadonlySet<string>,
) {
  requireResponseMatch(Array.isArray(page?.items) && page.items.length <= 200);
  const next = page.next_cursor;
  requireResponseMatch(page.has_more === true
    ? typeof next === "string" && !!next.trim() && !cursors.has(next) && page.items.length > 0
    : (page.has_more === false || page.has_more === undefined) && next === undefined);
  const ids = new Set(existing.map(feature => feature.task_id));
  for (const item of page.items) {
    requireResponseMatch(item?.session_id === sessionId && typeof item.task_id === "string" &&
      !!item.task_id.trim() && !ids.has(item.task_id) && typeof item.title === "string" &&
      typeof item.status === "string" && typeof item.can_decide === "boolean" &&
      typeof item.can_request_changes === "boolean" &&
      (item.run_id == null || (typeof item.run_id === "string" && !!item.run_id.trim())));
    ids.add(item.task_id);
  }
}

export function AutonomyPanel({
  api,
  projectId,
  reviewPolicy,
  permissions,
  onSelectTask,
}: AutonomyPanelProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [schedules, setSchedules] = React.useState<AutonomyScheduleView[]>([]);
  const [sessions, setSessions] = React.useState<AutonomySessionView[]>([]);
  const [proposals, setProposals] = React.useState<AutonomyProposalView[]>([]);
  const [decisions, setDecisions] = React.useState<AutonomyDecisionView[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [error, setError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [sessionStateFilter, setSessionStateFilter] = React.useState("");
  const [pending, setPending] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<Notice | null>(null);

  const [formOpen, setFormOpen] = React.useState(false);
  const [editingSchedule, setEditingSchedule] = React.useState<AutonomyScheduleView | null>(null);
  const [form, setForm] = React.useState<ScheduleFormState>(EMPTY_SCHEDULE_FORM);
  const [formError, setFormError] = React.useState<string | null>(null);

  const [activeSessionId, setActiveSessionId] = React.useState<string | null>(null);
  const [sessionDetail, setSessionDetail] = React.useState<AutonomySessionView | null>(null);
  const [sessionLoading, setSessionLoading] = React.useState(false);
  const [sessionError, setSessionError] = React.useState<unknown>(null);
  const [report, setReport] = React.useState<AutonomyReportView | null>(null);
  const [reportLoading, setReportLoading] = React.useState(false);
  const [reportError, setReportError] = React.useState<unknown>(null);
  const [reviewNote, setReviewNote] = React.useState("");
  const [stopMode, setStopMode] = React.useState(false);
  const [stopDetail, setStopDetail] = React.useState("");
  const [stopError, setStopError] = React.useState<string | null>(null);

  const [rejectProposal, setRejectProposal] = React.useState<AutonomyProposalView | null>(null);
  const [rejectFeedback, setRejectFeedback] = React.useState("");
  const [rejectError, setRejectError] = React.useState<string | null>(null);

  const [featureDecision, setFeatureDecision] = React.useState<{
    feature: AutonomyFeatureView;
    decision: AutonomyFeatureDecision;
  } | null>(null);
  const [featureNote, setFeatureNote] = React.useState("");
  const [featureError, setFeatureError] = React.useState<string | null>(null);

  const canManage = permissions.canManageAutonomy;
  const canDecide = permissions.canDecideAutonomyFeature;
  const sessionGeneration = React.useRef(0);
  const featureCursors = React.useRef(new Set<string>());
  const [pageLoading, setPageLoading] = React.useState(false);
  const [pageError, setPageError] = React.useState<unknown>(null);

  const resetSession = React.useCallback((id: string | null) => {
    sessionGeneration.current += 1;
    featureCursors.current.clear();
    setPageLoading(false);
    setPageError(null);
    setActiveSessionId(id);
    setSessionDetail(null);
    setSessionLoading(false);
    setSessionError(null);
    setReport(null);
    setReportLoading(false);
    setReportError(null);
    setReviewNote("");
    setStopMode(false);
    setStopDetail("");
    setStopError(null);
    setFeatureDecision(null);
    setFeatureNote("");
    setFeatureError(null);
  }, []);

  React.useLayoutEffect(() => {
    resetSession(null);
    return () => { sessionGeneration.current += 1; };
  }, [api, projectId, resetSession]);

  React.useEffect(() => {
    if (!canDecide) setFeatureDecision(null);
  }, [canDecide]);

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    Promise.all([
      api.listAutonomySchedules(projectId),
      api.listAutonomySessions(
        projectId,
        sessionStateFilter ? { state: sessionStateFilter } : undefined,
      ),
      api.listAutonomyProposals(projectId),
      api.listAutonomyDecisions(projectId),
    ])
      .then(([scheduleItems, sessionItems, proposalItems, decisionItems]) => {
        if (cancelled) return;
        setSchedules(scheduleItems);
        setSessions(sessionItems);
        setProposals(proposalItems);
        setDecisions(decisionItems);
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
  }, [api, projectId, reloadKey, sessionStateFilter]);

  React.useEffect(() => {
    setSchedules([]);
    setSessions([]);
    setProposals([]);
    setDecisions([]);
    setNotice(null);
    setActionError(null);
  }, [projectId]);

  const replaceSchedule = (updated: AutonomyScheduleView) => {
    setSchedules((previous) =>
      previous.map((schedule) => (schedule.id === updated.id ? updated : schedule)),
    );
  };

  const openCreateSchedule = () => {
    setEditingSchedule(null);
    setForm({ ...EMPTY_SCHEDULE_FORM, days: [1] });
    setFormError(null);
    setFormOpen(true);
  };

  const openEditSchedule = (schedule: AutonomyScheduleView) => {
    setEditingSchedule(schedule);
    setForm({
      name: schedule.name,
      cadence: schedule.cadence,
      timezone: schedule.timezone,
      startsAt: schedule.starts_at,
      localTime: schedule.local_time ?? "09:00",
      days: schedule.days_of_week.length > 0 ? [...schedule.days_of_week] : [1],
      intervalMinutes:
        schedule.interval_minutes !== undefined ? String(schedule.interval_minutes) : "60",
      durationMinutes: String(schedule.duration_minutes),
      budgetCapUsd: String(schedule.budget_cap_micros / 1_000_000),
      maxProposals: String(schedule.max_proposals),
      enabled: schedule.state === "enabled",
    });
    setFormError(null);
    setFormOpen(true);
  };

  const handleSaveSchedule = () => {
    if (!canManage || pending) return;
    const name = form.name.trim();
    const timezone = form.timezone.trim();
    const startsAtRaw = form.startsAt.trim();
    if (!name || !timezone || !startsAtRaw) {
      setFormError(t("autonomy.required"));
      return;
    }
    const startsAt = toIsoOrNull(startsAtRaw);
    if (!startsAt) {
      setFormError(t("autonomy.startsAtInvalid"));
      return;
    }
    const duration = parseInteger(form.durationMinutes);
    if (duration === null || duration < 5 || duration > 480) {
      setFormError(t("autonomy.durationInvalid"));
      return;
    }
    const budgetMicros = parseUsdMicros(form.budgetCapUsd);
    if (budgetMicros === null || budgetMicros > 1_000_000_000) {
      setFormError(t("autonomy.budgetInvalid"));
      return;
    }
    const maxProposals = parseInteger(form.maxProposals);
    if (maxProposals === null || maxProposals < 0 || maxProposals > 10) {
      setFormError(t("autonomy.maxProposalsInvalid"));
      return;
    }
    let intervalMinutes: number | null = null;
    if (form.cadence === "interval") {
      intervalMinutes = parseInteger(form.intervalMinutes);
      if (intervalMinutes === null || intervalMinutes < 15 || intervalMinutes > 10080) {
        setFormError(t("autonomy.intervalInvalid"));
        return;
      }
    }
    let localTime: string | null = null;
    if (form.cadence === "daily" || form.cadence === "weekly") {
      if (!TIME_RE.test(form.localTime.trim())) {
        setFormError(t("autonomy.localTimeRequired"));
        return;
      }
      localTime = form.localTime.trim();
    }
    if (form.cadence === "weekly" && form.days.length === 0) {
      setFormError(t("autonomy.daysRequired"));
      return;
    }
    setFormError(null);
    setPending("save-schedule");
    setActionError(null);
    setNotice(null);
    const request = editingSchedule
      ? api.updateAutonomySchedule(projectId, editingSchedule.id, {
          name,
          timezone,
          starts_at: startsAt,
          local_time: localTime,
          days_of_week: form.cadence === "weekly" ? [...form.days].sort((a, b) => a - b) : [],
          interval_minutes: intervalMinutes,
          duration_minutes: duration,
          budget_cap_micros: budgetMicros,
          max_proposals: maxProposals,
          expected_revision: editingSchedule.revision,
        })
      : api.createAutonomySchedule(projectId, {
          name,
          cadence: form.cadence,
          timezone,
          starts_at: startsAt,
          ...(localTime ? { local_time: localTime } : {}),
          ...(form.cadence === "weekly"
            ? { days_of_week: [...form.days].sort((a, b) => a - b) }
            : {}),
          ...(intervalMinutes !== null ? { interval_minutes: intervalMinutes } : {}),
          duration_minutes: duration,
          budget_cap_micros: budgetMicros,
          max_proposals: maxProposals,
          enabled: form.enabled,
        });
    request
      .then((saved) => {
        if (editingSchedule) {
          replaceSchedule(saved);
          setNotice({ key: "autonomy.saved" });
        } else {
          setSchedules((previous) => [saved, ...previous]);
          setNotice({ key: "autonomy.created" });
        }
        setFormOpen(false);
        setEditingSchedule(null);
      })
      .catch((caught: unknown) => setFormError(localizedError(i18n, caught)))
      .finally(() => setPending(null));
  };

  const runScheduleAction = (
    schedule: AutonomyScheduleView,
    action: "enable" | "pause" | "resume" | "cancel",
    doneKey: HubMessageKey,
  ) => {
    if (!canManage || pending) return;
    setPending(`${action}-${schedule.id}`);
    setActionError(null);
    setNotice(null);
    api
      .autonomyScheduleAction(projectId, schedule.id, action, schedule.revision)
      .then((updated) => {
        replaceSchedule(updated);
        setNotice({ key: doneKey });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const openSession = (sessionId: string) => {
    resetSession(sessionId);
    const generation = sessionGeneration.current;
    setSessionLoading(true);
    api
      .getAutonomySession(projectId, sessionId)
      .then(async (session) => {
        if (generation !== sessionGeneration.current) return;
        requireResponseMatch(session?.id === sessionId && session.project_id === projectId);
        const page = session.features === undefined
          ? await api.listAutonomySessionFeatures(projectId, sessionId)
          : { items: session.features, has_more: session.features_next_cursor !== undefined,
              next_cursor: session.features_next_cursor };
        if (generation !== sessionGeneration.current) return;
        checkFeaturePage(page, sessionId, [], featureCursors.current);
        if (page.next_cursor) featureCursors.current.add(page.next_cursor);
        setSessionDetail({ ...session, features: page.items, features_next_cursor: page.next_cursor });
      })
      .catch((caught: unknown) => {
        if (generation === sessionGeneration.current) setSessionError(caught);
      })
      .finally(() => {
        if (generation === sessionGeneration.current) setSessionLoading(false);
      });
  };

  const loadMoreFeatures = async () => {
    const cursor = sessionDetail?.features_next_cursor;
    if (!activeSessionId || !sessionDetail || !cursor || pageLoading) return;
    const generation = sessionGeneration.current;
    setPageLoading(true);
    setPageError(null);
    try {
      const page = await api.listAutonomySessionFeatures(projectId, activeSessionId, cursor);
      if (generation !== sessionGeneration.current) return;
      checkFeaturePage(page, activeSessionId, sessionDetail.features ?? [], featureCursors.current);
      if (page.next_cursor) featureCursors.current.add(page.next_cursor);
      // A decision may have updated a card while the next page was loading.
      setSessionDetail(current => current?.features_next_cursor === cursor ? {
        ...current,
        features: [...(current.features ?? []), ...page.items],
        features_next_cursor: page.next_cursor,
      } : current);
    } catch (caught) {
      if (generation === sessionGeneration.current) setPageError(caught);
    } finally {
      if (generation === sessionGeneration.current) setPageLoading(false);
    }
  };

  const applyReport = (updated: AutonomyReportView) => {
    requireResponseMatch(updated?.session_id === activeSessionId && updated.project_id === projectId &&
      typeof updated.id === "string" && !!updated.id.trim() &&
      Number.isSafeInteger(updated.version) && updated.version > 0);
    setReport(updated);
    setReviewNote("");
  };

  const reportFailure = (caught: unknown) => {
    setReport(null);
    setReportError(caught);
  };

  const loadReport = () => {
    if (!activeSessionId || pending || reportLoading) return;
    const generation = sessionGeneration.current;
    setReport(null);
    setReportLoading(true);
    setReportError(null);
    api
      .getAutonomyReport(projectId, activeSessionId)
      .then((result) => {
        if (generation === sessionGeneration.current) applyReport(result);
      })
      .catch((caught: unknown) => {
        if (generation === sessionGeneration.current) reportFailure(caught);
      })
      .finally(() => {
        if (generation === sessionGeneration.current) setReportLoading(false);
      });
  };

  const regenerateReport = () => {
    if (!activeSessionId || !canManage || pending || reportLoading) return;
    const generation = sessionGeneration.current;
    setPending("regenerate-report");
    setActionError(null);
    setNotice(null);
    setReportError(null);
    api
      .regenerateAutonomyReport(projectId, activeSessionId)
      .then((updated) => {
        if (generation !== sessionGeneration.current) return;
        applyReport(updated);
        setSessionDetail((previous) =>
          previous
            ? {
                ...previous,
                report_version: updated.version,
                report_generated_at: updated.generated_at,
              }
            : previous,
        );
        setSessions((previous) =>
          previous.map((session) =>
            session.id === updated.session_id
              ? {
                  ...session,
                  report_version: updated.version,
                  report_generated_at: updated.generated_at,
                }
              : session,
          ),
        );
        setNotice({ key: "autonomy.reportRegenerated" });
      })
      .catch((caught: unknown) => {
        if (generation === sessionGeneration.current) reportFailure(caught);
      })
      .finally(() => setPending(null));
  };

  const openFeatureDecision = (
    feature: AutonomyFeatureView,
    decision: AutonomyFeatureDecision,
  ) => {
    setFeatureDecision({ feature, decision });
    setFeatureNote("");
    setFeatureError(null);
  };

  const handleFeatureDecision = () => {
    if (!featureDecision || !activeSessionId || !canDecide || pending) return;
    const generation = sessionGeneration.current;
    const { feature, decision } = featureDecision;
    if (!feature.run_id || feature.session_id !== activeSessionId ||
        !sessionDetail?.features?.includes(feature)) return;
    const note = featureNote.trim();
    if (decision !== "approve" && !note) {
      setFeatureError(t("autonomy.featureNoteRequired"));
      return;
    }
    setFeatureError(null);
    setPending(`feature-${decision}-${feature.task_id}`);
    setActionError(null);
    setNotice(null);
    const doneKey: HubMessageKey =
      decision === "approve"
        ? "autonomy.featureApproved"
        : decision === "request_changes"
          ? "autonomy.featureChangesRequested"
          : "autonomy.featureRejected";
    api
      .decideAutonomyFeature(projectId, activeSessionId, feature.task_id, {
        decision,
        ...(note ? { note } : {}),
        run_id: feature.run_id,
      })
      .then((result) => {
        if (generation !== sessionGeneration.current) return;
        requireResponseMatch(result?.session_id === activeSessionId && result.task_id === feature.task_id &&
          result.run_id === feature.run_id && result.feature?.session_id === activeSessionId &&
          result.feature.task_id === feature.task_id && result.feature.run_id === feature.run_id);
        setSessionDetail((previous) =>
          previous
            ? {
                ...previous,
                features: (previous.features ?? []).map((item) =>
                  item.task_id === result.task_id ? result.feature : item,
                ),
              }
            : previous,
        );
        setFeatureDecision(null);
        setFeatureNote("");
        setNotice({ key: doneKey });
      })
      .catch((caught: unknown) => {
        if (generation !== sessionGeneration.current) return;
        if (blocksResubmission(caught) || (caught instanceof HubApiError && caught.status === 409)) {
          resetSession(activeSessionId);
          setSessionError(caught);
        } else {
          setFeatureError(localizedError(i18n, caught));
        }
      })
      .finally(() => setPending(null));
  };

  const markReviewed = () => {
    if (!activeSessionId || !canManage || pending || !report || reportLoading) return;
    const generation = sessionGeneration.current;
    setPending("review-report");
    setActionError(null);
    setNotice(null);
    api
      .markAutonomyReportReviewed(projectId, activeSessionId, reviewNote.trim() || undefined, report.version)
      .then((updated) => {
        if (generation !== sessionGeneration.current) return;
        requireResponseMatch(updated?.id === report.id && updated.version === report.version &&
          typeof updated.reviewed_at === "string" && !!updated.reviewed_at.trim());
        applyReport(updated);
        setNotice({ key: "autonomy.reviewedDone" });
      })
      .catch((caught: unknown) => {
        if (generation === sessionGeneration.current) reportFailure(caught);
      })
      .finally(() => setPending(null));
  };

  const handleStopSession = () => {
    if (!activeSessionId || !canManage || pending) return;
    const generation = sessionGeneration.current;
    setStopError(null);
    setPending("stop-session");
    setActionError(null);
    setNotice(null);
    api
      .stopAutonomySession(projectId, activeSessionId, stopDetail.trim() || undefined)
      .then((updated) => {
        if (generation !== sessionGeneration.current) return;
        requireResponseMatch(updated?.id === activeSessionId && updated.project_id === projectId);
        openSession(activeSessionId);
        setSessions((previous) =>
          previous.map((session) => (session.id === updated.id ? updated : session)),
        );
        setNotice({ key: "autonomy.stopDone" });
      })
      .catch((caught: unknown) => {
        if (generation === sessionGeneration.current) setStopError(localizedError(i18n, caught));
      })
      .finally(() => setPending(null));
  };

  const handleApproveProposal = (proposal: AutonomyProposalView) => {
    if (!canManage || pending) return;
    setPending(`approve-${proposal.id}`);
    setActionError(null);
    setNotice(null);
    api
      .approveAutonomyProposal(projectId, proposal.id)
      .then((updated) => {
        setProposals((previous) =>
          previous.map((item) => (item.id === updated.id ? updated : item)),
        );
        setNotice({ key: "autonomy.proposalApproved" });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleRejectProposal = () => {
    if (!rejectProposal || !canManage || pending) return;
    if (!rejectFeedback.trim()) {
      setRejectError(t("autonomy.rejectFeedbackRequired"));
      return;
    }
    const target = rejectProposal;
    setRejectError(null);
    setPending(`reject-${target.id}`);
    setActionError(null);
    setNotice(null);
    api
      .rejectAutonomyProposal(projectId, target.id, rejectFeedback.trim())
      .then((updated) => {
        setProposals((previous) =>
          previous.map((item) => (item.id === updated.id ? updated : item)),
        );
        setRejectProposal(null);
        setRejectFeedback("");
        setNotice({ key: "autonomy.proposalRejected" });
      })
      .catch((caught: unknown) => setRejectError(localizedError(i18n, caught)))
      .finally(() => setPending(null));
  };

  const bannerVariant = reviewPolicy === "full_autonomy" ? "warning" : "info";

  return (
    <section
      data-hub-view="autonomy"
      aria-label={t("autonomy.title")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas"
    >
      <div className="flex flex-wrap items-center gap-2 border-b border-subtle bg-toolbar px-2 py-1.5">
        <Timer className="size-3.5 text-muted" aria-hidden="true" />
        <h2 className="text-sm font-semibold text-primary">{t("autonomy.title")}</h2>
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
      <div className="min-h-0 flex-1 overflow-auto p-3">
        <div
          role="note"
          data-autonomy-banner={reviewPolicy === "full_autonomy" ? "full_autonomy" : "human_approval"}
          className={
            bannerVariant === "warning"
              ? "mb-2 rounded-md border border-warning-border bg-warning-bg px-3 py-2 text-xs text-warning"
              : "mb-2 rounded-md border border-info-border bg-info-bg px-3 py-2 text-xs text-info"
          }
        >
          {reviewPolicy === "full_autonomy"
            ? t("autonomy.fullAutonomyBanner")
            : t("autonomy.humanReviewBanner")}
        </div>
        {!canManage ? (
          <p className="mb-2 rounded-sm border border-default bg-panel-raised px-2 py-1 text-xs text-secondary">
            {t("settings.managerOnly")}
          </p>
        ) : null}
        {notice ? (
          <div
            role="status"
            aria-live="polite"
            data-autonomy-notice={notice.key}
            className="mb-2 rounded-md border border-success-border bg-success-bg px-3 py-2 text-xs text-success"
          >
            {t(notice.key, notice.params)}
          </div>
        ) : null}
        {actionError ? (
          <div
            role="alert"
            className="mb-2 rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
          >
            {localizedError(i18n, actionError)}
          </div>
        ) : null}
        {loading && schedules.length === 0 && sessions.length === 0 && proposals.length === 0 ? (
          <p role="status" className="rounded-md border border-subtle bg-panel p-3 text-xs text-secondary">
            {t("settings.loading")}
          </p>
        ) : null}
        {error ? (
          <div
            role="alert"
            data-hub-state={
              isRevokedError(error) ? "revoked" : isNetworkError(error) ? "offline" : "error"
            }
            className="mb-2 flex items-center justify-between gap-2 rounded-md border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
          >
            <span>{localizedError(i18n, error)}</span>
            <Button variant="secondary" size="xs" onClick={() => setReloadKey((key) => key + 1)}>
              {t("common.retry")}
            </Button>
          </div>
        ) : null}

        <div className="mx-auto grid max-w-6xl gap-3">
          <section aria-label={t("autonomy.schedules")} className="grid gap-2 rounded-md border border-subtle bg-panel p-3">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                {t("autonomy.schedules")}
              </h3>
              <Badge variant="outline" data-autonomy-schedule-count={schedules.length}>
                {i18n.formatNumber(schedules.length)}
              </Badge>
              {canManage ? (
                <Button
                  variant="primary"
                  size="xs"
                  className="ml-auto"
                  data-autonomy-new-schedule="true"
                  onClick={openCreateSchedule}
                >
                  <Plus className="size-3" aria-hidden="true" />
                  {t("autonomy.newSchedule")}
                </Button>
              ) : null}
            </div>
            {schedules.length === 0 ? (
              <p className="rounded-md border border-dashed border-default bg-canvas p-3 text-xs text-muted">
                {t("autonomy.emptySchedules")}
              </p>
            ) : (
              <ul className="grid gap-2" role="list" aria-label={t("autonomy.schedules")}>
                {schedules.map((schedule) => (
                  <li
                    key={schedule.id}
                    data-autonomy-schedule={schedule.id}
                    data-schedule-state={schedule.state}
                    className="grid gap-1 rounded-sm border border-subtle bg-panel-raised p-2 text-xs"
                  >
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="font-medium text-primary">{schedule.name}</span>
                      <Badge
                        variant={
                          schedule.state === "enabled"
                            ? "success"
                            : schedule.state === "paused"
                              ? "warning"
                              : schedule.state === "cancelled" || schedule.state === "completed"
                                ? "neutral"
                                : "info"
                        }
                      >
                        {t(`autonomy.state.${schedule.state}`)}
                      </Badge>
                      <Badge variant="outline">{t(`autonomy.cadence.${schedule.cadence}`)}</Badge>
                      <span className="font-mono text-xs text-muted">{schedule.timezone}</span>
                      <Badge variant="outline">
                        {t("schedule.revision", { revision: schedule.revision })}
                      </Badge>
                    </div>
                    <p className="text-xs text-muted">
                      {i18n.formatDate(schedule.starts_at)}
                      {schedule.local_time ? ` · ${schedule.local_time}` : ""}
                      {schedule.interval_minutes ? ` · ${schedule.interval_minutes} min` : ""}
                      {schedule.days_of_week.length > 0
                        ? ` · ${schedule.days_of_week
                            .map((day) => t(DAY_KEYS[day] ?? "schedule.day.1"))
                            .join(", ")}`
                        : ""}
                      {` · ${schedule.duration_minutes} min`}
                      {` · ${i18n.formatCost(schedule.budget_cap_micros)}`}
                    </p>
                    {schedule.next_occurrence_at ? (
                      <p className="text-xs text-info">
                        {t("autonomy.nextOccurrence", {
                          time: i18n.formatDate(schedule.next_occurrence_at),
                        })}
                      </p>
                    ) : null}
                    <p className="text-xs text-muted">
                      {t("autonomy.occurrences", { count: schedule.occurrence_count })}
                    </p>
                    {canManage ? (
                      <div className="flex flex-wrap items-center gap-1">
                        {schedule.state === "draft" || schedule.state === "enabled" || schedule.state === "paused" ? (
                          <Button
                            variant="secondary"
                            size="xs"
                            data-autonomy-action="edit"
                            onClick={() => openEditSchedule(schedule)}
                            disabled={pending !== null}
                          >
                            {t("common.edit")}
                          </Button>
                        ) : null}
                        {schedule.state === "draft" ? (
                          <Button
                            variant="primary"
                            size="xs"
                            data-autonomy-action="enable"
                            onClick={() =>
                              runScheduleAction(schedule, "enable", "autonomy.enabledDone")
                            }
                            disabled={pending !== null}
                          >
                            {t("autonomy.enable")}
                          </Button>
                        ) : null}
                        {schedule.state === "enabled" ? (
                          <Button
                            variant="secondary"
                            size="xs"
                            data-autonomy-action="pause"
                            onClick={() => runScheduleAction(schedule, "pause", "autonomy.pausedDone")}
                            disabled={pending !== null}
                          >
                            {t("autonomy.pause")}
                          </Button>
                        ) : null}
                        {schedule.state === "paused" ? (
                          <Button
                            variant="primary"
                            size="xs"
                            data-autonomy-action="resume"
                            onClick={() =>
                              runScheduleAction(schedule, "resume", "autonomy.resumedDone")
                            }
                            disabled={pending !== null}
                          >
                            {t("autonomy.resume")}
                          </Button>
                        ) : null}
                        {schedule.state !== "cancelled" && schedule.state !== "completed" ? (
                          <Button
                            variant="ghost"
                            size="xs"
                            className="text-danger"
                            data-autonomy-action="cancel"
                            onClick={() =>
                              runScheduleAction(schedule, "cancel", "autonomy.cancelledDone")
                            }
                            disabled={pending !== null}
                          >
                            {t("autonomy.cancel")}
                          </Button>
                        ) : null}
                      </div>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
          </section>

          <div className="grid gap-3 lg:grid-cols-2">
            <section aria-label={t("autonomy.sessions")} className="grid content-start gap-2 rounded-md border border-subtle bg-panel p-3">
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                  {t("autonomy.sessions")}
                </h3>
                <Badge variant="outline" data-autonomy-session-count={sessions.length}>
                  {i18n.formatNumber(sessions.length)}
                </Badge>
                <label className="ml-auto flex items-center gap-1 text-xs text-secondary" htmlFor="hub-autonomy-session-filter">
                  {t("autonomy.filterState")}
                  <Select
                    id="hub-autonomy-session-filter"
                    value={sessionStateFilter}
                    onChange={(event) => setSessionStateFilter(event.target.value)}
                    wrapperClassName="w-28"
                  >
                    <option value="">{t("runs.filterAllStatuses")}</option>
                    {[
                      "scheduled",
                      "starting",
                      "running",
                      "finalizing",
                      "completed",
                      "stopped",
                      "failed",
                      "skipped",
                      "cancelled",
                      "expired",
                    ].map((state) => (
                      <option key={state} value={state}>
                        {state}
                      </option>
                    ))}
                  </Select>
                </label>
              </div>
              {sessions.length === 0 ? (
                <p className="rounded-md border border-dashed border-default bg-canvas p-3 text-xs text-muted">
                  {t("autonomy.sessionEmpty")}
                </p>
              ) : (
                <ul className="grid gap-1.5" role="list" aria-label={t("autonomy.sessions")}>
                  {sessions.map((session) => (
                    <li
                      key={session.id}
                      data-autonomy-session={session.id}
                      data-session-state={session.state}
                      className="grid gap-1 rounded-sm border border-subtle bg-panel-raised p-2 text-xs"
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <Badge
                          variant={
                            session.state === "running"
                              ? "info"
                              : session.state === "completed"
                                ? "success"
                                : session.state === "failed" || session.state === "stopped"
                                  ? "danger"
                                  : "neutral"
                          }
                        >
                          {session.state}
                        </Badge>
                        <span className="text-primary">{session.occurrence_at_local}</span>
                        {session.dst_adjustment !== "none" ? (
                          <Badge variant="outline">{session.dst_adjustment}</Badge>
                        ) : null}
                      </div>
                      <p className="text-xs text-muted">
                        {t("autonomy.budgetSpend", {
                          spend: i18n.formatCost(session.spend_micros),
                          cap: i18n.formatCost(session.budget_cap_micros),
                        })}
                        {session.report_version ? ` · report v${session.report_version}` : ""}
                      </p>
                      <div>
                        <Button
                          variant="secondary"
                          size="xs"
                          data-autonomy-session-open={session.id}
                          onClick={() => openSession(session.id)}
                        >
                          {t("autonomy.viewSession")}
                        </Button>
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </section>

            <section aria-label={t("autonomy.proposals")} className="grid content-start gap-2 rounded-md border border-subtle bg-panel p-3">
              <div className="flex items-center gap-2">
                <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                  {t("autonomy.proposals")}
                </h3>
                <Badge variant="outline" data-autonomy-proposal-count={proposals.length}>
                  {i18n.formatNumber(proposals.length)}
                </Badge>
              </div>
              {proposals.length === 0 ? (
                <p className="rounded-md border border-dashed border-default bg-canvas p-3 text-xs text-muted">
                  {t("autonomy.proposalEmpty")}
                </p>
              ) : (
                <ul className="grid gap-2" role="list" aria-label={t("autonomy.proposals")}>
                  {proposals.map((proposal) => (
                    <li
                      key={proposal.id}
                      data-autonomy-proposal={proposal.id}
                      data-proposal-state={proposal.state}
                      className="grid gap-1 rounded-sm border border-subtle bg-panel-raised p-2 text-xs"
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="font-medium text-primary">{proposal.title}</span>
                        <Badge
                          variant={
                            proposal.state === "promoted"
                              ? "success"
                              : proposal.state === "rejected"
                                ? "danger"
                                : "warning"
                          }
                        >
                          {t(
                            proposal.state === "proposed" ||
                              proposal.state === "promoted" ||
                              proposal.state === "rejected" ||
                              proposal.state === "expired"
                              ? `autonomy.proposalState.${proposal.state}`
                              : "autonomy.proposalState.proposed",
                          )}
                        </Badge>
                        {proposal.role_key ? (
                          <Badge variant="outline">{proposal.role_key}</Badge>
                        ) : null}
                        <Badge variant="outline">
                          {t("board.priorityValue", { priority: proposal.priority })}
                        </Badge>
                        <span className="text-muted">
                          {i18n.formatCost(proposal.estimated_budget_micros)}
                        </span>
                      </div>
                      {proposal.description ? (
                        <p className="whitespace-pre-wrap break-words text-secondary">
                          {proposal.description}
                        </p>
                      ) : null}
                      {proposal.acceptance_criteria ? (
                        <p className="whitespace-pre-wrap break-words text-secondary">
                          {t("task.section.acceptance")}: {proposal.acceptance_criteria}
                        </p>
                      ) : null}
                      {proposal.rationale ? (
                        <p className="whitespace-pre-wrap break-words text-secondary">
                          {t("metrics.rationale")}: {proposal.rationale}
                        </p>
                      ) : null}
                      {proposal.feedback ? (
                        <p className="rounded-sm border border-subtle bg-panel px-2 py-1 text-secondary">
                          {proposal.feedback}
                        </p>
                      ) : null}
                      <div className="flex flex-wrap gap-1.5">
                        <Button
                          variant="ghost"
                          size="xs"
                          data-autonomy-proposal-session={proposal.session_id}
                          onClick={() => openSession(proposal.session_id)}
                        >
                          {t("autonomy.openSession")}
                        </Button>
                        {proposal.task_id ? (
                          <Button
                            variant="secondary"
                            size="xs"
                            data-autonomy-proposal-task={proposal.task_id}
                            onClick={() => onSelectTask?.(proposal.task_id as string)}
                          >
                            {t("runs.openTask")}
                          </Button>
                        ) : null}
                      </div>
                      {proposal.state === "proposed" && canManage ? (
                        <div className="flex flex-wrap gap-1.5">
                          <Button
                            variant="primary"
                            size="xs"
                            data-autonomy-proposal-approve={proposal.id}
                            onClick={() => handleApproveProposal(proposal)}
                            disabled={pending !== null}
                          >
                            {pending === `approve-${proposal.id}`
                              ? t("common.working")
                              : t("autonomy.approveProposal")}
                          </Button>
                          <Button
                            variant="danger"
                            size="xs"
                            data-autonomy-proposal-reject={proposal.id}
                            onClick={() => {
                              setRejectProposal(proposal);
                              setRejectFeedback("");
                              setRejectError(null);
                            }}
                            disabled={pending !== null}
                          >
                            {t("autonomy.rejectProposal")}
                          </Button>
                        </div>
                      ) : null}
                    </li>
                  ))}
                </ul>
              )}
            </section>
          </div>

          <section aria-label={t("autonomy.decisions")} className="grid gap-2 rounded-md border border-subtle bg-panel p-3">
            <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
              {t("autonomy.decisions")}
            </h3>
            {decisions.length === 0 ? (
              <p className="text-xs text-muted">{t("autonomy.decisionEmpty")}</p>
            ) : (
              <ul className="grid gap-1 text-xs" data-autonomy-decisions="true">
                {decisions.slice(0, 20).map((decision) => (
                  <li
                    key={decision.id}
                    className="flex flex-wrap items-center gap-1.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1"
                  >
                    <span className="font-medium text-primary">{decision.kind}</span>
                    <Badge variant="outline">{decision.actor}</Badge>
                    <span className="text-muted">{i18n.formatDate(decision.created_at)}</span>
                    {decision.feedback ? (
                      <span className="text-secondary">{decision.feedback}</span>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
          </section>
        </div>
      </div>

      <Dialog open={formOpen} onOpenChange={setFormOpen}>
        <DialogContent className="max-h-[85vh] max-w-lg overflow-y-auto">
          <DialogHeader>
            <DialogTitle>
              {editingSchedule ? t("autonomy.editTitle") : t("autonomy.createTitle")}
            </DialogTitle>
            <DialogDescription>{t("autonomy.title")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-autonomy-name">
              {t("autonomy.name")}
              <Input
                id="hub-autonomy-name"
                value={form.name}
                onChange={(event) => setForm({ ...form, name: event.target.value })}
                required
              />
            </label>
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-autonomy-cadence">
                {t("autonomy.cadence")}
                <Select
                  id="hub-autonomy-cadence"
                  value={form.cadence}
                  disabled={Boolean(editingSchedule)}
                  onChange={(event) =>
                    setForm({ ...form, cadence: event.target.value as AutonomyCadence })
                  }
                >
                  {(["once", "interval", "daily", "weekly"] as AutonomyCadence[]).map((cadence) => (
                    <option key={cadence} value={cadence}>
                      {t(`autonomy.cadence.${cadence}`)}
                    </option>
                  ))}
                </Select>
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-autonomy-timezone">
                {t("autonomy.timezone")}
                <Input
                  id="hub-autonomy-timezone"
                  value={form.timezone}
                  onChange={(event) => setForm({ ...form, timezone: event.target.value })}
                />
              </label>
            </div>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-autonomy-starts">
              {t("autonomy.startsAt")}
              <Input
                id="hub-autonomy-starts"
                placeholder="2026-03-28T10:05:00.000Z"
                value={form.startsAt}
                onChange={(event) => setForm({ ...form, startsAt: event.target.value })}
              />
            </label>
            {form.cadence === "interval" ? (
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-autonomy-interval">
                {t("autonomy.intervalMinutes")}
                <Input
                  id="hub-autonomy-interval"
                  inputMode="numeric"
                  value={form.intervalMinutes}
                  onChange={(event) => setForm({ ...form, intervalMinutes: event.target.value })}
                />
              </label>
            ) : null}
            {form.cadence === "daily" || form.cadence === "weekly" ? (
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-autonomy-local-time">
                {t("autonomy.localTime")}
                <Input
                  id="hub-autonomy-local-time"
                  value={form.localTime}
                  onChange={(event) => setForm({ ...form, localTime: event.target.value })}
                />
              </label>
            ) : null}
            {form.cadence === "weekly" ? (
              <fieldset className="flex flex-wrap items-center gap-2">
                <legend className="sr-only">{t("autonomy.days")}</legend>
                {DAYS.map((day) => (
                  <label key={day} className="inline-flex items-center gap-1 text-xs text-secondary">
                    <input
                      type="checkbox"
                      aria-label={t(`schedule.day.${day}`)}
                      checked={form.days.includes(day)}
                      onChange={() =>
                        setForm({
                          ...form,
                          days: form.days.includes(day)
                            ? form.days.filter((value) => value !== day)
                            : [...form.days, day].sort((a, b) => a - b),
                        })
                      }
                      className="size-3.5 accent-[var(--atrium-brand)]"
                    />
                    {t(`schedule.day.${day}`)}
                  </label>
                ))}
              </fieldset>
            ) : null}
            <div className="grid gap-2 sm:grid-cols-3">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-autonomy-duration">
                {t("autonomy.durationMinutes")}
                <Input
                  id="hub-autonomy-duration"
                  inputMode="numeric"
                  value={form.durationMinutes}
                  onChange={(event) => setForm({ ...form, durationMinutes: event.target.value })}
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-autonomy-budget">
                {t("autonomy.budgetCap")}
                <Input
                  id="hub-autonomy-budget"
                  inputMode="decimal"
                  value={form.budgetCapUsd}
                  onChange={(event) => setForm({ ...form, budgetCapUsd: event.target.value })}
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-autonomy-proposals">
                {t("autonomy.maxProposals")}
                <Input
                  id="hub-autonomy-proposals"
                  inputMode="numeric"
                  value={form.maxProposals}
                  onChange={(event) => setForm({ ...form, maxProposals: event.target.value })}
                />
              </label>
            </div>
            {!editingSchedule ? (
              <label className="flex items-center gap-2 text-xs text-secondary">
                <input
                  type="checkbox"
                  checked={form.enabled}
                  onChange={(event) => setForm({ ...form, enabled: event.target.checked })}
                  className="size-3.5 accent-[var(--atrium-brand)]"
                />
                {t("autonomy.enabledOnCreate")}
              </label>
            ) : null}
            {formError ? (
              <p role="alert" className="text-xs text-danger">
                {formError}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setFormOpen(false)} disabled={pending !== null}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={handleSaveSchedule}
              disabled={pending !== null}
              data-autonomy-save-schedule="true"
            >
              {pending === "save-schedule"
                ? t("common.working")
                : editingSchedule
                  ? t("autonomy.save")
                  : t("autonomy.create")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={activeSessionId !== null}
        onOpenChange={(open) => {
          if (!open) resetSession(null);
        }}
      >
        <DialogContent className="max-h-[85vh] max-w-lg overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{t("autonomy.sessionDetail")}</DialogTitle>
            <DialogDescription>{activeSessionId ?? ""}</DialogDescription>
          </DialogHeader>
          {sessionLoading ? (
            <p role="status" className="text-xs text-secondary">
              {t("settings.loading")}
            </p>
          ) : null}
          {sessionError && activeSessionId ? (
            <div>
              <p role="alert" className="text-xs text-danger">
                {localizedError(i18n, sessionError)}
              </p>
              <Button variant="secondary" size="xs" onClick={() => openSession(activeSessionId)}>
                {t("common.retry")}
              </Button>
            </div>
          ) : null}
          {sessionDetail ? (
            <div className="grid gap-2 text-xs" data-autonomy-session-detail={sessionDetail.id}>
              <div className="flex flex-wrap items-center gap-1.5">
                <Badge variant="outline">{sessionDetail.state}</Badge>
                <Badge variant="outline">{sessionDetail.occurrence_at_local}</Badge>
                <Badge variant="outline">{sessionDetail.dst_adjustment}</Badge>
                {sessionDetail.loop_started_by_session ? (
                  <Badge variant="info">{t("autonomy.loopStarted")}</Badge>
                ) : null}
              </div>
              <p className="text-muted">
                {t("autonomy.budgetSpend", {
                  spend: i18n.formatCost(sessionDetail.spend_micros),
                  cap: i18n.formatCost(sessionDetail.budget_cap_micros),
                })}
              </p>
              {sessionDetail.stop_reason ? (
                <p className="rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-secondary">
                  {sessionDetail.stop_reason}
                  {sessionDetail.stop_detail ? `: ${sessionDetail.stop_detail}` : ""}
                </p>
              ) : null}

              <div className="flex flex-wrap items-center gap-1.5">
                <Button
                  variant="secondary"
                  size="xs"
                  data-autonomy-load-report="true"
                  onClick={loadReport}
                  disabled={pending !== null || reportLoading || !sessionDetail.report_version}
                >
                  {reportLoading ? t("common.loading") : reportError ? t("common.retry") : t("autonomy.loadReport")}
                </Button>
                {canManage ? (
                  <Button
                    variant="secondary"
                    size="xs"
                    data-autonomy-regenerate-report="true"
                    onClick={regenerateReport}
                    disabled={pending !== null || reportLoading}
                  >
                    {pending === "regenerate-report"
                      ? t("common.working")
                      : t("autonomy.regenerateReport")}
                  </Button>
                ) : null}
                {canManage && !TERMINAL_SESSION_STATES.has(sessionDetail.state) ? (
                  <Button
                    variant="danger"
                    size="xs"
                    data-autonomy-stop-session="true"
                    onClick={() => {
                      setStopMode(true);
                      setStopDetail("");
                      setStopError(null);
                    }}
                    disabled={pending !== null}
                  >
                    {t("autonomy.stopSession")}
                  </Button>
                ) : null}
              </div>
              {!sessionDetail.report_version ? (
                <p className="text-muted">{t("autonomy.reportNone")}</p>
              ) : null}
              {stopMode ? (
                <div
                  data-autonomy-stop-form="true"
                  className="grid gap-2 rounded-sm border border-danger-border bg-danger-bg p-2"
                >
                  <p className="font-medium text-danger">{t("autonomy.stopTitle")}</p>
                  <label className="grid gap-1 text-secondary" htmlFor="hub-autonomy-stop-detail">
                    {t("autonomy.stopDetail")}
                    <Textarea
                      id="hub-autonomy-stop-detail"
                      rows={2}
                      value={stopDetail}
                      onChange={(event) => setStopDetail(event.target.value)}
                    />
                  </label>
                  {stopError ? (
                    <p role="alert" className="text-danger">
                      {stopError}
                    </p>
                  ) : null}
                  <div className="flex justify-end gap-1.5">
                    <Button
                      variant="secondary"
                      size="xs"
                      onClick={() => setStopMode(false)}
                      disabled={pending !== null}
                    >
                      {t("common.cancel")}
                    </Button>
                    <Button
                      variant="danger"
                      size="xs"
                      data-autonomy-stop-confirm="true"
                      onClick={handleStopSession}
                      disabled={pending !== null}
                    >
                      {pending === "stop-session" ? t("common.working") : t("autonomy.stopSession")}
                    </Button>
                  </div>
                </div>
              ) : null}

              <div className="grid gap-1.5" data-autonomy-features="true">
                <h4 className="text-xs font-semibold text-secondary">
                  {t("autonomy.features")}
                </h4>
                {(sessionDetail.features ?? []).length === 0 ? (
                  <p className="text-muted">{t("autonomy.featureEmpty")}</p>
                ) : (
                  (sessionDetail.features ?? []).map((feature) => (
                    <div
                      key={feature.task_id}
                      data-autonomy-feature={feature.task_id}
                      data-feature-status={feature.status}
                      className="grid gap-1 rounded-sm border border-subtle bg-panel-raised p-2"
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="font-medium text-primary">{feature.title}</span>
                        <Badge variant="outline">{feature.status}</Badge>
                        {feature.run_status ? (
                          <Badge variant="outline">
                            {feature.run_status}
                          </Badge>
                        ) : null}
                        {feature.attempt_number ? (
                          <span className="text-muted">
                            {t("autonomy.featureRun", {
                              status: feature.run_status ?? "missing",
                              attempt: feature.attempt_number,
                            })}
                          </span>
                        ) : null}
                      </div>
                      {feature.branch_name || feature.commit_sha ? (
                        <p className="break-all font-mono text-xs text-muted">
                          {feature.branch_name ?? ""}
                          {feature.commit_sha ? ` · ${feature.commit_sha}` : ""}
                        </p>
                      ) : null}
                      <FeatureVerification feature={feature} />
                      {feature.reviewer_verdict || feature.reviewer_feedback ? (
                        <p className="text-secondary">
                          {feature.reviewer_verdict
                            ? `${t("review.agentVerdict")}: ${feature.reviewer_verdict}`
                            : ""}
                          {feature.reviewer_feedback ? ` — ${feature.reviewer_feedback}` : ""}
                        </p>
                      ) : null}
                      {feature.decision ? (
                        <p
                          data-feature-decision={feature.decision.decision}
                          className="rounded-sm border border-subtle bg-panel px-2 py-1 text-secondary"
                        >
                          {t(
                            feature.decision.decision === "approve"
                              ? "autonomy.featureDecision.approve"
                              : feature.decision.decision === "request_changes"
                                ? "autonomy.featureDecision.request_changes"
                                : "autonomy.featureDecision.reject",
                          )}
                          {feature.decision.note ? ` — ${feature.decision.note}` : ""}
                        </p>
                      ) : null}
                      {feature.can_decide && feature.run_id && canDecide ? (
                        <div className="flex flex-wrap gap-1.5">
                          <Button
                            variant="primary"
                            size="xs"
                            data-autonomy-feature-approve={feature.task_id}
                            onClick={() => openFeatureDecision(feature, "approve")}
                            disabled={pending !== null}
                          >
                            {t("autonomy.approveFeature")}
                          </Button>
                          {feature.can_request_changes ? (
                            <Button
                              variant="secondary"
                              size="xs"
                              data-autonomy-feature-request-changes={feature.task_id}
                              onClick={() => openFeatureDecision(feature, "request_changes")}
                              disabled={pending !== null}
                            >
                              {t("autonomy.requestChangesFeature")}
                            </Button>
                          ) : null}
                          <Button
                            variant="danger"
                            size="xs"
                            data-autonomy-feature-reject={feature.task_id}
                            onClick={() => openFeatureDecision(feature, "reject")}
                            disabled={pending !== null}
                          >
                            {t("autonomy.rejectFeature")}
                          </Button>
                        </div>
                      ) : null}
                    </div>
                  ))
                )}
                {pageError ? <p role="alert" className="text-danger">{localizedError(i18n, pageError)}</p> : null}
                {sessionDetail.features_next_cursor ? (
                  <Button variant="secondary" size="xs" disabled={pageLoading} onClick={loadMoreFeatures}>
                    {pageLoading ? t("common.loading") : pageError ? t("common.retry") : t("autonomy.loadMoreFeatures")}
                  </Button>
                ) : null}
              </div>

              {reportError ? (
                <p role="alert" className="text-danger">
                  {localizedError(i18n, reportError)}
                </p>
              ) : null}
              {report ? (
                <div className="grid gap-2" data-autonomy-report={report.id}>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <h4 className="text-xs font-semibold text-secondary">
                      {t("autonomy.reportTitle")}
                    </h4>
                    <Badge variant="outline">v{report.version}</Badge>
                    <Badge variant="outline">{report.trigger}</Badge>
                    <span className="text-muted">{i18n.formatDate(report.generated_at)}</span>
                  </div>
                  <p className="break-all font-mono text-xs text-muted">
                    {report.content_hash}
                  </p>
                  <pre className="max-h-48 overflow-auto rounded-sm border border-subtle bg-canvas p-2 font-mono text-xs text-primary">
                    {JSON.stringify(report.report, null, 2)}
                  </pre>
                  {report.reviewed_at ? (
                    <p
                      data-autonomy-report-reviewed="true"
                      className="rounded-sm border border-success-border bg-success-bg px-2 py-1 text-success"
                    >
                      {t("autonomy.reportReviewed", {
                        time: i18n.formatDate(report.reviewed_at),
                      })}
                      {report.review_note ? ` — ${report.review_note}` : ""}
                    </p>
                  ) : canManage ? (
                    <div className="grid gap-2 rounded-sm border border-subtle bg-panel-raised p-2">
                      <label className="grid gap-1 text-secondary" htmlFor="hub-autonomy-review-note">
                        {t("autonomy.reportReviewNote")}
                        <Textarea
                          id="hub-autonomy-review-note"
                          rows={2}
                          value={reviewNote}
                          onChange={(event) => setReviewNote(event.target.value)}
                        />
                      </label>
                      <div>
                        <Button
                          variant="primary"
                          size="xs"
                          data-autonomy-report-reviewed-submit="true"
                          onClick={markReviewed}
                          disabled={pending !== null}
                        >
                          {pending === "review-report"
                            ? t("common.working")
                            : t("autonomy.markReviewed")}
                        </Button>
                      </div>
                    </div>
                  ) : null}
                </div>
              ) : null}
            </div>
          ) : null}
        </DialogContent>
      </Dialog>

      <Dialog
        open={canDecide && featureDecision !== null}
        onOpenChange={(open) => {
          if (!open) {
            setFeatureDecision(null);
            setFeatureNote("");
            setFeatureError(null);
          }
        }}
      >
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("autonomy.featureDecisionTitle")}</DialogTitle>
            <DialogDescription>{featureDecision?.feature.title ?? ""}</DialogDescription>
          </DialogHeader>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-autonomy-feature-note">
            {t("autonomy.featureNote")}
            <Textarea
              id="hub-autonomy-feature-note"
              rows={3}
              value={featureNote}
              onChange={(event) => setFeatureNote(event.target.value)}
            />
          </label>
          {featureError ? (
            <p role="alert" className="text-xs text-danger">
              {featureError}
            </p>
          ) : null}
          <DialogFooter>
            <Button
              variant="secondary"
              onClick={() => setFeatureDecision(null)}
              disabled={pending !== null}
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant={
                featureDecision?.decision === "approve"
                  ? "primary"
                  : featureDecision?.decision === "reject"
                    ? "danger"
                    : "secondary"
              }
              onClick={handleFeatureDecision}
              disabled={pending !== null}
              data-autonomy-feature-decision-confirm="true"
            >
              {pending?.startsWith("feature-")
                ? t("common.working")
                : featureDecision?.decision === "approve"
                  ? t("autonomy.approveFeature")
                  : featureDecision?.decision === "reject"
                    ? t("autonomy.rejectFeature")
                    : t("autonomy.requestChangesFeature")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={rejectProposal !== null}
        onOpenChange={(open) => {
          if (!open) {
            setRejectProposal(null);
            setRejectFeedback("");
            setRejectError(null);
          }
        }}
      >
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("autonomy.rejectTitle")}</DialogTitle>
            <DialogDescription>{rejectProposal?.title ?? ""}</DialogDescription>
          </DialogHeader>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-autonomy-reject-feedback">
            {t("autonomy.rejectFeedback")}
            <Textarea
              id="hub-autonomy-reject-feedback"
              rows={3}
              value={rejectFeedback}
              onChange={(event) => setRejectFeedback(event.target.value)}
            />
          </label>
          {rejectError ? (
            <p role="alert" className="text-xs text-danger">
              {rejectError}
            </p>
          ) : null}
          <DialogFooter>
            <Button
              variant="secondary"
              onClick={() => setRejectProposal(null)}
              disabled={pending !== null}
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant="danger"
              onClick={handleRejectProposal}
              disabled={pending !== null}
              data-autonomy-reject-confirm="true"
            >
              {pending?.startsWith("reject-") ? t("common.working") : t("autonomy.rejectProposal")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  );
}

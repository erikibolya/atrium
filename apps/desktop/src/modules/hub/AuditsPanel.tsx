import * as React from "react";
import { RefreshCw, ShieldCheck, Plus } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import { Badge, Button, Input, Select } from "@atrium/ui";
import { queryKeys } from "../../lib/events/reconcile";
import type { HubMessageKey, TranslateParams } from "./catalog";
import { isNetworkError, isRevokedError, localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import type { HubPermissions } from "./permissions";
import { AuditRequestDialog } from "./AuditRequestDialog";
import type {
  AuditFindingSeverity,
  AuditFindingStatus,
  AuditFindingView,
  AuditReportView,
  AuditRequestView,
  HubApi,
} from "./types";

const SEVERITIES: AuditFindingSeverity[] = ["critical", "high", "medium", "low", "info"];

const severityTone: Record<
  AuditFindingSeverity,
  "neutral" | "info" | "warning" | "success" | "danger"
> = {
  critical: "danger",
  high: "danger",
  medium: "warning",
  low: "info",
  info: "neutral",
};

const findingStatusTone: Record<
  AuditFindingStatus,
  "neutral" | "info" | "warning" | "success" | "danger"
> = {
  open: "info",
  created: "success",
  dismissed: "neutral",
};

const findingStatusKey: Record<AuditFindingStatus, HubMessageKey> = {
  open: "audits.status.open",
  created: "audits.status.created",
  dismissed: "audits.status.dismissed",
};

function findingStatus(finding: AuditFindingView): AuditFindingStatus {
  return finding.status ?? "open";
}

export interface AuditsPanelProps {
  api: HubApi;
  projectId: string;
  permissions: HubPermissions;
  onSelectTask: (taskId: string) => void;
}

interface Notice {
  key: HubMessageKey;
  params?: TranslateParams;
}

export function AuditsPanel({ api, projectId, permissions, onSelectTask }: AuditsPanelProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const queryClient = useQueryClient();
  const [reports, setReports] = React.useState<AuditReportView[]>([]);
  const [requests, setRequests] = React.useState<AuditRequestView[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [error, setError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [severity, setSeverity] = React.useState("");
  const [appliedSeverity, setAppliedSeverity] = React.useState("");
  const [notice, setNotice] = React.useState<Notice | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [pending, setPending] = React.useState<string | null>(null);
  const [auditCreateOpen, setAuditCreateOpen] = React.useState(false);

  const [selectedReportId, setSelectedReportId] = React.useState<string | null>(null);
  const [detail, setDetail] = React.useState<AuditReportView | null>(null);
  const [detailLoading, setDetailLoading] = React.useState(false);
  const [detailError, setDetailError] = React.useState<unknown>(null);
  const [selectedFindings, setSelectedFindings] = React.useState<string[]>([]);
  const [remediationPriority, setRemediationPriority] = React.useState("");
  const [remediationRole, setRemediationRole] = React.useState("");
  const [remediationError, setRemediationError] = React.useState<string | null>(null);
  const [dismissReasons, setDismissReasons] = React.useState<Record<string, string>>({});

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    api
      .listAuditReports(
        projectId,
        appliedSeverity ? { severity: [appliedSeverity as AuditFindingSeverity] } : undefined,
      )
      .then((items) => {
        if (cancelled) return;
        setReports(items);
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
  }, [api, projectId, appliedSeverity, reloadKey]);

  React.useEffect(() => {
    let cancelled = false;
    api
      .listAuditRequests(projectId)
      .then((items) => {
        if (!cancelled) setRequests(items);
      })
      .catch(() => {
        if (!cancelled) setRequests([]);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, reloadKey]);

  React.useEffect(() => {
    setReports([]);
    setRequests([]);
    setSelectedReportId(null);
    setDetail(null);
    setNotice(null);
    setActionError(null);
    setSelectedFindings([]);
    setDismissReasons({});
  }, [projectId]);

  const openReport = (reportId: string) => {
    setSelectedReportId(reportId);
    setDetail(null);
    setDetailError(null);
    setSelectedFindings([]);
    setRemediationError(null);
    setDismissReasons({});
    setDetailLoading(true);
    api
      .getAuditReport(reportId)
      .then((report) => setDetail(report))
      .catch((caught: unknown) => setDetailError(caught))
      .finally(() => setDetailLoading(false));
  };

  const toggleFinding = (key: string) => {
    setSelectedFindings((previous) =>
      previous.includes(key) ? previous.filter((item) => item !== key) : [...previous, key],
    );
  };

  const handleRemediation = (mode: "all" | "selected") => {
    if (!detail || !permissions.canWriteTask || pending) return;
    if (mode === "selected" && selectedFindings.length === 0) {
      setRemediationError(t("audits.remediationRequired"));
      return;
    }
    const orderedSelected = detail.findings
      .map((finding) => finding.finding_key)
      .filter((key) => selectedFindings.includes(key));
    const priorityRaw = remediationPriority.trim();
    let priority: number | undefined;
    if (priorityRaw) {
      if (!/^-?\d+$/.test(priorityRaw)) {
        setRemediationError(t("common.error.validation"));
        return;
      }
      priority = Number.parseInt(priorityRaw, 10);
    }
    setRemediationError(null);
    setPending(mode === "all" ? "remediate-all" : "remediate-selected");
    setActionError(null);
    setNotice(null);
    api
      .createRemediationTasks(detail.id, {
        mode,
        ...(mode === "selected" ? { finding_keys: orderedSelected } : {}),
        ...(priority !== undefined ? { priority } : {}),
        ...(remediationRole.trim() ? { role_key: remediationRole.trim() } : {}),
      })
      .then((result) => {
        const count = result.tasks.length || result.links.length;
        const linkedKeys = new Set(result.links.map((link) => link.finding_key));
        setDetail((previous) => {
          if (!previous) return previous;
          const existing = new Set(
            previous.remediation_links.map((link) => `${link.finding_key}:${link.remediation_task_id}`),
          );
          const merged = [
            ...previous.remediation_links,
            ...result.links.filter(
              (link) => !existing.has(`${link.finding_key}:${link.remediation_task_id}`),
            ),
          ];
          const findings = previous.findings.map((finding) =>
            linkedKeys.has(finding.finding_key) && findingStatus(finding) !== "dismissed"
              ? { ...finding, status: "created" as const }
              : finding,
          );
          return { ...previous, findings, remediation_links: merged };
        });
        setSelectedFindings([]);
        setNotice({ key: "audits.remediationCreated", params: { count } });
        void queryClient.invalidateQueries({ queryKey: queryKeys.board(projectId) });
        void queryClient.invalidateQueries({ queryKey: queryKeys.needsAttention(projectId) });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleDismissFinding = (findingKey: string) => {
    if (!detail || !permissions.canWriteTask || pending) return;
    const reason = (dismissReasons[findingKey] ?? "").trim();
    setActionError(null);
    setNotice(null);
    setPending(`dismiss-${findingKey}`);
    api
      .dismissAuditFinding(detail.id, findingKey, reason ? { reason } : {})
      .then((updated) => {
        setDetail(updated);
        setReports((previous) =>
          previous.map((report) => (report.id === updated.id ? updated : report)),
        );
        setDismissReasons((previous) => {
          const next = { ...previous };
          delete next[findingKey];
          return next;
        });
        setNotice({ key: "audits.findingDismissed" });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleRestoreFinding = (findingKey: string) => {
    if (!detail || !permissions.canWriteTask || pending) return;
    setActionError(null);
    setNotice(null);
    setPending(`restore-${findingKey}`);
    api
      .restoreAuditFinding(detail.id, findingKey)
      .then((updated) => {
        setDetail(updated);
        setReports((previous) =>
          previous.map((report) => (report.id === updated.id ? updated : report)),
        );
        setNotice({ key: "audits.findingRestored" });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleAuditRequestCreated = (created: AuditRequestView) => {
    setNotice({ key: "audits.requestCreated" });
    setRequests((previous) => [created, ...previous]);
    void queryClient.invalidateQueries({ queryKey: queryKeys.board(projectId) });
    void queryClient.invalidateQueries({ queryKey: queryKeys.needsAttention(projectId) });
    setReloadKey((key) => key + 1);
  };

  const canCreateTask = permissions.canWriteTask && !permissions.readOnlyProject;
  const listErrorState = isRevokedError(error)
    ? "revoked"
    : isNetworkError(error)
      ? "offline"
      : "error";

  return (
    <section
      data-hub-view="audits"
      data-update-pending={pending !== null || Object.values(dismissReasons).some(Boolean)}
      aria-label={t("audits.title")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas"
    >
      <div className="flex flex-wrap items-center gap-2 border-b border-subtle bg-toolbar px-2 py-1.5">
        <ShieldCheck className="size-3.5 text-muted" aria-hidden="true" />
        <h2 className="text-sm font-semibold text-primary">{t("audits.title")}</h2>
        <Badge variant="outline" data-audit-report-count={reports.length}>
          {i18n.formatNumber(reports.length)}
        </Badge>
        <div className="ml-auto flex flex-wrap items-center gap-1.5">
          <label className="sr-only" htmlFor="hub-audits-filter-severity">
            {t("audits.filterSeverity")}
          </label>
          <Select
            id="hub-audits-filter-severity"
            aria-label={t("audits.filterSeverity")}
            value={severity}
            onChange={(event) => {
              setSeverity(event.target.value);
              setAppliedSeverity(event.target.value);
            }}
            wrapperClassName="w-36"
          >
            <option value="">{t("audits.severityAll")}</option>
            {SEVERITIES.map((item) => (
              <option key={item} value={item}>
                {t(`audits.severity.${item}`)}
              </option>
            ))}
          </Select>
          <Button
            variant="ghost"
            size="xs"
            onClick={() => setReloadKey((key) => key + 1)}
            disabled={loading}
          >
            <RefreshCw className="size-3" aria-hidden="true" />
            {t("common.refresh")}
          </Button>
          {canCreateTask ? (
            <>
              <Button
                variant="primary"
                size="xs"
                data-audits-new-request="true"
                data-audits-new-task="true"
                onClick={() => setAuditCreateOpen(true)}
              >
                <Plus className="size-3" aria-hidden="true" />
                {t("audits.newAuditRequest")}
              </Button>
              <AuditRequestDialog
                api={api}
                projectId={projectId}
                open={auditCreateOpen}
                onOpenChange={setAuditCreateOpen}
                onCreated={handleAuditRequestCreated}
              />
            </>
          ) : null}
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-auto p-3">
        {notice ? (
          <div
            role="status"
            aria-live="polite"
            data-audits-notice={notice.key}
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
        <div className="mx-auto grid max-w-6xl gap-3 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.3fr)]">
          <div className="grid content-start gap-3">
          <section aria-label={t("audits.requests")} className="grid content-start gap-2">
            <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
              {t("audits.requests")}
            </h3>
            {requests.length === 0 ? (
              <p
                data-audit-requests-empty="true"
                className="rounded-md border border-dashed border-default bg-panel p-3 text-xs text-muted"
              >
                {t("audits.requestsEmpty")}
              </p>
            ) : (
              <ul className="grid gap-2" role="list" aria-label={t("audits.requests")}>
                {requests.map((request) => (
                  <li
                    key={request.id}
                    data-audit-request={request.id}
                    className="grid gap-1 rounded-md border border-subtle bg-panel p-2 text-xs"
                  >
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="min-w-0 flex-1 truncate font-medium text-primary">
                        {request.title}
                      </span>
                      <Badge variant="outline" data-audit-request-mode={request.mode}>
                        {t(`audits.mode.${request.mode}`)}
                      </Badge>
                    </div>
                    <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted">
                      <Badge variant="outline" data-audit-request-scope={request.scope}>
                        {t("audits.requestScope")}: {t(`audits.scope.${request.scope}`)}
                      </Badge>
                      {request.mode === "auto_create" ? (
                        <>
                          <Badge
                            variant="outline"
                            data-audit-request-threshold={request.auto_threshold}
                          >
                            {t("audits.requestThresholdShort", {
                              severity: t(`audits.severity.${request.auto_threshold}`),
                            })}
                          </Badge>
                          <Badge variant="outline" data-audit-request-max={request.auto_max_tasks}>
                            {t("audits.requestMaxShort", {
                              count: request.auto_max_tasks,
                            })}
                          </Badge>
                        </>
                      ) : null}
                      {request.budget_micros !== undefined ? (
                        <Badge variant="outline" data-audit-request-budget-display="true">
                          {i18n.formatCost(request.budget_micros)}
                        </Badge>
                      ) : null}
                      <span data-audit-request-status={request.task_status}>
                        {t("audits.requestTaskStatus", {
                          status: t(`status.${request.task_status}`),
                        })}
                      </span>
                      {request.auto_created_count > 0 ? (
                        <Badge
                          variant="success"
                          data-audit-request-auto-created={request.auto_created_count}
                        >
                          {t("audits.requestAutoCreated", {
                            count: i18n.formatNumber(request.auto_created_count),
                          })}
                        </Badge>
                      ) : null}
                    </div>
                    {request.focus_note ? (
                      <p
                        data-audit-request-focus-display="true"
                        className="whitespace-pre-wrap break-words text-secondary"
                      >
                        {t("audits.requestFocusLabel", { note: request.focus_note })}
                      </p>
                    ) : null}
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="font-mono text-xs text-muted">
                        {t("audits.requestTask", { id: request.task_id })}
                      </span>
                      {request.report_id ? (
                        <Button
                          variant="secondary"
                          size="xs"
                          className="ml-auto"
                          data-audit-request-open-report={request.report_id}
                          onClick={() => openReport(request.report_id!)}
                        >
                          {t("audits.openReport")}
                        </Button>
                      ) : null}
                      <Button
                        variant="ghost"
                        size="xs"
                        className={request.report_id ? "" : "ml-auto"}
                        data-audit-request-open-task={request.task_id}
                        onClick={() => onSelectTask(request.task_id)}
                      >
                        {t("audits.openTask")}
                      </Button>
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </section>
          <section aria-label={t("audits.reports")} className="grid content-start gap-2">
            <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
              {t("audits.reports")}
            </h3>
            {loading && reports.length === 0 ? (
              <p role="status" className="rounded-md border border-subtle bg-panel p-3 text-xs text-secondary">
                {t("settings.loading")}
              </p>
            ) : null}
            {error ? (
              <div
                role="alert"
                data-hub-state={listErrorState}
                className="flex items-center justify-between gap-2 rounded-md border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
              >
                <span>{localizedError(i18n, error)}</span>
                <Button variant="secondary" size="xs" onClick={() => setReloadKey((key) => key + 1)}>
                  {t("common.retry")}
                </Button>
              </div>
            ) : null}
            {!loading && !error && reports.length === 0 ? (
              <p className="rounded-md border border-dashed border-default bg-panel p-3 text-xs text-muted">
                {t("audits.empty")}
              </p>
            ) : null}
            {reports.length > 0 ? (
              <ul className="grid gap-2" role="list" aria-label={t("audits.reports")}>
                {reports.map((report) => (
                  <li
                    key={report.id}
                    data-audit-report={report.id}
                    className={`grid gap-1 rounded-md border p-2 text-xs ${
                      selectedReportId === report.id
                        ? "border-brand bg-selected"
                        : "border-subtle bg-panel"
                    }`}
                  >
                    <p className="line-clamp-3 whitespace-pre-wrap break-words text-primary">
                      {report.summary}
                    </p>
                    <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted">
                      <Badge variant="outline">
                        {t("audits.findings")}: {i18n.formatNumber(report.findings.length)}
                      </Badge>
                      <span>{t("audits.task", { id: report.task_id })}</span>
                      <span>{i18n.formatDate(report.created_at)}</span>
                    </div>
                    <div className="flex flex-wrap items-center gap-1.5">
                      {report.findings.slice(0, 4).map((finding) => (
                        <Badge key={finding.finding_key} variant={severityTone[finding.severity]}>
                          {finding.severity}
                        </Badge>
                      ))}
                      <Button
                        variant="secondary"
                        size="xs"
                        className="ml-auto"
                        data-audit-open={report.id}
                        onClick={() => openReport(report.id)}
                      >
                        {t("autonomy.viewSession")}
                      </Button>
                    </div>
                  </li>
                ))}
              </ul>
            ) : null}
          </section>
          </div>

          <section
            aria-label={t("audits.detailTitle")}
            className="grid content-start gap-2 rounded-md border border-subtle bg-panel p-3 text-xs"
          >
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                {t("audits.detailTitle")}
              </h3>
              {detail ? (
                <Button
                  variant="ghost"
                  size="xs"
                  className="ml-auto"
                  onClick={() => {
                    setSelectedReportId(null);
                    setDetail(null);
                  }}
                >
                  {t("audits.hideDetail")}
                </Button>
              ) : null}
            </div>
            {!selectedReportId ? (
              <p className="text-muted">{t("audits.reports")}</p>
            ) : detailLoading ? (
              <p role="status" className="text-secondary">
                {t("audits.loadingDetail")}
              </p>
            ) : detailError ? (
              <p role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-danger">
                {localizedError(i18n, detailError)}
              </p>
            ) : detail ? (
              <div className="grid gap-3" data-audit-detail={detail.id}>
                <div>
                  <h4 className="mb-1 text-xs uppercase tracking-wide text-muted">
                    {t("audits.summary")}
                  </h4>
                  <p className="whitespace-pre-wrap break-words text-primary">{detail.summary}</p>
                </div>
                <div className="flex flex-wrap items-center gap-1.5">
                  <Badge variant="outline">{t("audits.task", { id: detail.task_id })}</Badge>
                  <Badge variant="outline">{t("audits.run", { id: detail.run_id })}</Badge>
                  {detail.redaction.redacted ? (
                    <Badge variant="warning">
                      {t("audits.redacted", { count: detail.redaction.redacted_fields })}
                    </Badge>
                  ) : null}
                  <span className="text-muted">
                    {t("audits.createdAt", { time: i18n.formatDate(detail.created_at) })}
                  </span>
                </div>
                <div>
                  <h4 className="mb-1 text-xs uppercase tracking-wide text-muted">
                    {t("audits.scope")}
                  </h4>
                  <p className="whitespace-pre-wrap break-words text-primary">
                    {detail.scope.description}
                  </p>
                  {detail.scope.paths.length > 0 ? (
                    <div className="mt-1">
                      <p className="text-xs uppercase tracking-wide text-muted">
                        {t("audits.paths")}
                      </p>
                      <ul className="list-disc pl-4 font-mono text-xs text-secondary">
                        {detail.scope.paths.map((path) => (
                          <li key={path} className="break-all">
                            {path}
                          </li>
                        ))}
                      </ul>
                    </div>
                  ) : null}
                </div>

                <div>
                  <h4 className="mb-1 text-xs uppercase tracking-wide text-muted">
                    {t("audits.findings")} ({i18n.formatNumber(detail.findings.length)})
                  </h4>
                  {detail.findings.length === 0 ? (
                    <p className="text-muted">{t("audits.noFindings")}</p>
                  ) : (
                    <ul className="grid gap-2" data-audit-findings="true">
                      {detail.findings.map((finding) => {
                        const status = findingStatus(finding);
                        const reasonId = `hub-audit-dismiss-reason-${finding.finding_key}`;
                        return (
                          <li
                            key={finding.finding_key}
                            data-audit-finding={finding.finding_key}
                            data-audit-finding-status-value={status}
                            className="grid gap-1 rounded-sm border border-subtle bg-panel-raised p-2"
                          >
                            <div className="flex flex-wrap items-center gap-1.5">
                              {permissions.canWriteTask ? (
                                <input
                                  type="checkbox"
                                  aria-label={t("audits.selectFinding", { key: finding.finding_key })}
                                  checked={selectedFindings.includes(finding.finding_key)}
                                  onChange={() => toggleFinding(finding.finding_key)}
                                  disabled={status === "dismissed"}
                                  className="size-3.5 accent-[var(--atrium-brand)]"
                                />
                              ) : null}
                              <Badge variant={severityTone[finding.severity]}>{finding.severity}</Badge>
                              <Badge
                                variant={findingStatusTone[status]}
                                data-audit-finding-status={status}
                              >
                                {t(findingStatusKey[status])}
                              </Badge>
                              <span className="font-mono text-xs text-muted">
                                {finding.finding_key}
                              </span>
                              {finding.title ? (
                                <span className="font-medium text-primary">{finding.title}</span>
                              ) : null}
                            </div>
                            <p className="whitespace-pre-wrap break-words text-primary">
                              {finding.description}
                            </p>
                            <div>
                              <p className="text-xs uppercase tracking-wide text-muted">
                                {t("audits.findingRemediation")}
                              </p>
                              <p className="whitespace-pre-wrap break-words text-secondary">
                                {finding.recommended_remediation}
                              </p>
                            </div>
                            {finding.evidence_refs.length > 0 ? (
                              <div>
                                <p className="text-xs uppercase tracking-wide text-muted">
                                  {t("audits.evidenceRefs")}
                                </p>
                                <ul className="list-disc pl-4 font-mono text-xs text-secondary">
                                  {finding.evidence_refs.map((ref, index) => (
                                    <li key={`${finding.finding_key}-ref-${index}`} className="break-all">
                                      {ref}
                                    </li>
                                  ))}
                                </ul>
                              </div>
                            ) : null}
                            {status === "dismissed" ? (
                              <div className="grid gap-1.5 rounded-sm border border-subtle bg-canvas p-1.5">
                                <p
                                  data-audit-dismiss-reason-display={finding.finding_key}
                                  className="whitespace-pre-wrap break-words text-secondary"
                                >
                                  {finding.dismiss_reason
                                    ? t("audits.dismissedReason", { reason: finding.dismiss_reason })
                                    : t("audits.dismissedNoReason")}
                                </p>
                                {permissions.canWriteTask ? (
                                  <div>
                                    <Button
                                      variant="secondary"
                                      size="xs"
                                      data-audit-restore={finding.finding_key}
                                      onClick={() => handleRestoreFinding(finding.finding_key)}
                                      disabled={pending !== null}
                                    >
                                      {pending === `restore-${finding.finding_key}`
                                        ? t("common.working")
                                        : t("audits.restoreFinding")}
                                    </Button>
                                  </div>
                                ) : null}
                              </div>
                            ) : null}
                            {status === "open" && permissions.canWriteTask ? (
                              <div className="grid gap-1.5 rounded-sm border border-subtle bg-canvas p-1.5">
                                <label
                                  htmlFor={reasonId}
                                  className="text-xs text-secondary"
                                >
                                  {t("audits.dismissReason")}
                                </label>
                                <Input
                                  id={reasonId}
                                  data-audit-dismiss-input={finding.finding_key}
                                  value={dismissReasons[finding.finding_key] ?? ""}
                                  maxLength={2000}
                                  placeholder={t("audits.dismissReasonPlaceholder")}
                                  onChange={(event) =>
                                    setDismissReasons((previous) => ({
                                      ...previous,
                                      [finding.finding_key]: event.target.value,
                                    }))
                                  }
                                />
                                <div>
                                  <Button
                                    variant="secondary"
                                    size="xs"
                                    data-audit-dismiss={finding.finding_key}
                                    onClick={() => handleDismissFinding(finding.finding_key)}
                                    disabled={pending !== null}
                                  >
                                    {pending === `dismiss-${finding.finding_key}`
                                      ? t("common.working")
                                      : t("audits.dismissFinding")}
                                  </Button>
                                </div>
                              </div>
                            ) : null}
                          </li>
                        );
                      })}
                    </ul>
                  )}
                </div>

                {detail.findings.length > 0 && permissions.canWriteTask ? (
                  <div
                    data-audit-remediation="true"
                    className="grid gap-2 rounded-sm border border-subtle bg-panel-raised p-2"
                  >
                    <div className="grid gap-2 sm:grid-cols-2">
                      <label className="grid gap-1 text-secondary" htmlFor="hub-audit-remediation-priority">
                        {t("audits.remediationPriority")}
                        <Input
                          id="hub-audit-remediation-priority"
                          inputMode="numeric"
                          value={remediationPriority}
                          onChange={(event) => setRemediationPriority(event.target.value)}
                        />
                      </label>
                      <label className="grid gap-1 text-secondary" htmlFor="hub-audit-remediation-role">
                        {t("audits.remediationRole")}
                        <Input
                          id="hub-audit-remediation-role"
                          value={remediationRole}
                          onChange={(event) => setRemediationRole(event.target.value)}
                        />
                      </label>
                    </div>
                    <div className="flex flex-wrap gap-1.5">
                      <Button
                        variant="primary"
                        size="xs"
                        data-audit-remediate-all="true"
                        onClick={() => handleRemediation("all")}
                        disabled={pending !== null}
                      >
                        {pending === "remediate-all"
                          ? t("common.working")
                          : t("audits.createRemediationAll")}
                      </Button>
                      <Button
                        variant="secondary"
                        size="xs"
                        data-audit-remediate-selected="true"
                        onClick={() => handleRemediation("selected")}
                        disabled={pending !== null}
                      >
                        {pending === "remediate-selected"
                          ? t("common.working")
                          : t("audits.createRemediationSelected")}
                      </Button>
                    </div>
                    {remediationError ? (
                      <p role="alert" className="text-xs text-danger">
                        {remediationError}
                      </p>
                    ) : null}
                  </div>
                ) : null}

                {detail.remediation_links.length > 0 ? (
                  <div data-audit-remediation-links="true">
                    <h4 className="mb-1 text-xs uppercase tracking-wide text-muted">
                      {t("audits.remediationLinks")}
                    </h4>
                    <ul className="grid gap-1">
                      {detail.remediation_links.map((link) => (
                        <li
                          key={`${link.finding_key}-${link.remediation_task_id}`}
                          className="flex flex-wrap items-center gap-1.5"
                        >
                          <span className="font-mono text-xs text-primary">
                            {t("audits.remediationTask", {
                              key: link.finding_key,
                              task: link.remediation_task_id,
                            })}
                          </span>
                          <Button
                            variant="ghost"
                            size="xs"
                            onClick={() => onSelectTask(link.remediation_task_id)}
                          >
                            {t("audits.openTask")}
                          </Button>
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : null}

                {detail.artifact_refs.length > 0 ? (
                  <div>
                    <h4 className="mb-1 text-xs uppercase tracking-wide text-muted">
                      {t("audits.artifactRefs")}
                    </h4>
                    <ul className="grid gap-1" data-audit-artifact-refs="true">
                      {detail.artifact_refs.map((ref, index) => (
                        <li
                          key={`${ref.sha256}-${index}`}
                          className="rounded-sm border border-subtle bg-canvas p-1.5"
                        >
                          <div className="flex flex-wrap items-center gap-1.5">
                            <Badge variant="outline">{ref.kind}</Badge>
                            <span className="break-all font-mono text-xs text-primary">
                              {ref.path}
                            </span>
                            <span className="text-muted">
                              {ref.mime} · {i18n.formatNumber(ref.size_bytes)} B
                            </span>
                          </div>
                          <p className="break-all font-mono text-xs text-muted">
                            {ref.sha256}
                          </p>
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : null}
              </div>
            ) : null}
          </section>
        </div>
      </div>
    </section>
  );
}

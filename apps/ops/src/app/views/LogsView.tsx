import * as React from "react";
import { Copy, Download, FileText, ScrollText } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  Input,
  Select,
  cn,
} from "@atrium/ui";
import { localizedError } from "../../lib/errors";
import { useOpsI18n } from "../../lib/i18n";
import type { OpsLogEntry, OpsLogLevel, OpsLogsQuery, OpsLogRetentionView } from "../../lib/types";
import type { OpsViewProps } from "../view-types";
import { EmptyState, ErrorState, LoadingState, OpsPanel, StateBadge } from "../components";
import { LogWindow } from "./logs/LogWindow";

const LEVELS: OpsLogLevel[] = ["trace", "debug", "info", "warn", "error"];

interface LogFilters {
  level: string;
  target: string;
  requestId: string;
  projectId: string;
  workerId: string;
  actorId: string;
  q: string;
  since: string;
}

const EMPTY_FILTERS: LogFilters = {
  level: "",
  target: "",
  requestId: "",
  projectId: "",
  workerId: "",
  actorId: "",
  q: "",
  since: "",
};

export function toLogsQuery(filters: LogFilters): OpsLogsQuery {
  const query: OpsLogsQuery = { limit: 50 };
  if (filters.level) query.level = filters.level as OpsLogLevel;
  if (filters.target.trim()) query.target = filters.target.trim();
  if (filters.requestId.trim()) query.request_id = filters.requestId.trim();
  if (filters.projectId.trim()) query.project_id = filters.projectId.trim();
  if (filters.workerId.trim()) query.worker_id = filters.workerId.trim();
  if (filters.actorId.trim()) query.actor_id = filters.actorId.trim();
  if (filters.q.trim()) query.q = filters.q.trim();
  if (filters.since.trim()) query.since = filters.since.trim();
  return query;
}

export function logEntryHasRedaction(entry: OpsLogEntry): boolean {
  try {
    return JSON.stringify(entry).includes("[REDACTED]");
  } catch {
    return false;
  }
}

function sanitizeFields(fields: Record<string, unknown>): Record<string, unknown> {
  return JSON.parse(JSON.stringify(fields, (key, value) =>
    /authorization|cookie|password|passwd|secret|token|api[_-]?key|private[_-]?key/i.test(key)
      ? "[REDACTED]"
      : value,
  ));
}

export function sanitizeLogEntry(entry: OpsLogEntry): OpsLogEntry {
  // The server redacts before persistence/emission. The UI only copies known safe fields (never
  // arbitrary extra keys from unknown responses) into the read-only detail/export JSON.
  return {
    seq: entry.seq,
    timestamp: entry.timestamp,
    level: entry.level,
    target: entry.target,
    message: entry.message,
    ...(entry.request_id ? { request_id: entry.request_id } : {}),
    ...(entry.project_id ? { project_id: entry.project_id } : {}),
    ...(entry.actor_id ? { actor_id: entry.actor_id } : {}),
    ...(entry.worker_id ? { worker_id: entry.worker_id } : {}),
    ...(entry.action ? { action: entry.action } : {}),
    ...(entry.status ? { status: entry.status } : {}),
    ...(entry.latency_ms !== undefined ? { latency_ms: entry.latency_ms } : {}),
    ...(entry.fields ? { fields: sanitizeFields(entry.fields) } : {}),
  };
}

export function logsExportJson(items: readonly OpsLogEntry[]): string {
  return JSON.stringify({ items: items.map(sanitizeLogEntry) }, null, 2);
}

interface LogsState {
  items: OpsLogEntry[];
  nextCursor?: string;
  hasMore: boolean;
  retention?: OpsLogRetentionView;
  loading: boolean;
  loadingMore: boolean;
  error?: unknown;
}

export function LogsView({ api, refreshKey, onAuthError, initialProjectId = "" }: OpsViewProps & { initialProjectId?: string }) {
  const i18n = useOpsI18n();
  const { t, formatDateTime, formatBytes, formatNumber } = i18n;
  const [draft, setDraft] = React.useState<LogFilters>({ ...EMPTY_FILTERS, projectId: initialProjectId });
  const [applied, setApplied] = React.useState<LogFilters>(draft);
  const [selected, setSelected] = React.useState<OpsLogEntry | null>(null);
  const [copied, setCopied] = React.useState<boolean | null>(null);
  const copyRequest = React.useRef(0);
  const trigger = React.useRef<HTMLButtonElement | null>(null);
  const [state, setState] = React.useState<LogsState>({
    items: [],
    hasMore: false,
    loading: true,
    loadingMore: false,
  });
  const requestRef = React.useRef(0);

  const loadLogs = React.useCallback(
    async (cursor: string | undefined, append: boolean, signal?: AbortSignal) => {
      const requestId = ++requestRef.current;
      if (!append) {
        copyRequest.current++;
        setSelected(null);
      }
      setState((previous) => ({
        ...previous,
        loading: !append,
        loadingMore: append,
        error: undefined,
        ...(append ? {} : { items: [] }),
      }));
      try {
        const query = { ...toLogsQuery(applied), ...(cursor ? { cursor } : {}) };
        const page = await api.getLogs(query, signal);
        if (signal?.aborted || requestId !== requestRef.current) return;
        const incoming = page.items.map(sanitizeLogEntry);
        setState((previous) => {
          const items = append ? [...previous.items] : [];
          const seen = new Set(items.map(item => item.seq));
          for (const entry of incoming) {
            if (seen.has(entry.seq)) continue;
            seen.add(entry.seq);
            items.push(entry);
          }
          return {
            items,
            nextCursor: page.next_cursor,
            hasMore: page.has_more && !!page.next_cursor && page.next_cursor !== cursor,
            retention: page.retention,
            loading: false,
            loadingMore: false,
          };
        });
      } catch (error) {
        if (signal?.aborted || (error instanceof Error && error.name === "AbortError")) return;
        if (requestId !== requestRef.current) return;
        if (onAuthError(error)) {
          setState((previous) => ({ ...previous, loading: false, loadingMore: false }));
          return;
        }
        setState((previous) => ({
          ...previous,
          loading: false,
          loadingMore: false,
          error,
        }));
      }
    },
    [api, applied, onAuthError],
  );

  React.useEffect(() => {
    const controller = new AbortController();
    void loadLogs(undefined, false, controller.signal);
    return () => {
      requestRef.current++;
      controller.abort();
    };
  }, [loadLogs, refreshKey]);

  const applyFilters = (event: React.FormEvent) => {
    event.preventDefault();
    setApplied({ ...draft });
  };
  const clearFilters = () => {
    setDraft(EMPTY_FILTERS);
    setApplied(EMPTY_FILTERS);
  };
  const updateField = (key: keyof LogFilters, value: string) => {
    setDraft((previous) => ({ ...previous, [key]: value }));
  };

  const copyDetail = async () => {
    if (!selected) return;
    const request = ++copyRequest.current;
    const json = JSON.stringify(selected, null, 2);
    try {
      await navigator.clipboard.writeText(json);
      if (request === copyRequest.current) setCopied(true);
    } catch {
      if (request === copyRequest.current) setCopied(false);
    }
  };

  const downloadView = () => {
    const json = logsExportJson(state.items);
    try {
      if (typeof URL.createObjectURL !== "function") return;
      const blob = new Blob([json], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = "atrium-ops-logs.json";
      anchor.click();
      URL.revokeObjectURL(url);
    } catch {
      // Download is best-effort in constrained browsers.
    }
  };

  return (
    <div data-testid="ops-logs" className="flex min-h-0 min-w-0 flex-1 flex-col gap-2 overflow-auto p-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h1 className="text-sm font-semibold text-primary">{t("logs.title")}</h1>
        <Button
          variant="secondary"
          size="xs"
          onClick={downloadView}
          disabled={state.items.length === 0}
        >
          <Download aria-hidden="true" className="size-3" />
          {t("logs.download")}
        </Button>
      </div>

      {state.retention ? (
        <div
          role="note"
          data-slot="logs-retention"
          className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1.5 text-xs text-warning"
        >
          <div className="font-semibold">{t("logs.retentionTitle")}</div>
          <div className="text-[11px] text-secondary">{t("logs.retentionCaveat")}</div>
          <div className="font-mono text-[11px] text-secondary">
            {t("logs.retentionStats", {
              stored: formatNumber(state.retention.stored_entries),
              capacity: formatNumber(state.retention.capacity_entries),
              bytes: formatBytes(state.retention.stored_bytes),
              dropped: formatNumber(state.retention.dropped_entries),
            })}
          </div>
        </div>
      ) : null}

      <form
        aria-label={t("logs.filters")}
        onSubmit={applyFilters}
        className="grid grid-cols-2 gap-2 rounded-sm border border-subtle bg-panel p-2 md:grid-cols-4 xl:grid-cols-8"
      >
        <label className="flex min-w-0 flex-col gap-1 text-[11px] text-muted">
          {t("logs.level")}
          <Select
            aria-label={t("logs.level")}
            value={draft.level}
            onChange={(event) => updateField("level", event.target.value)}
          >
            <option value="">{t("logs.level.all")}</option>
            {LEVELS.map((level) => (
              <option key={level} value={level}>
                {t(`logs.level.${level}`)}
              </option>
            ))}
          </Select>
        </label>
        <label className="flex min-w-0 flex-col gap-1 text-[11px] text-muted">
          {t("logs.target")}
          <Input
            aria-label={t("logs.target")}
            placeholder={t("logs.targetPlaceholder")}
            value={draft.target}
            onChange={(event) => updateField("target", event.target.value)}
          />
        </label>
        <label className="flex min-w-0 flex-col gap-1 text-[11px] text-muted">
          {t("logs.requestId")}
          <Input
            aria-label={t("logs.requestId")}
            value={draft.requestId}
            onChange={(event) => updateField("requestId", event.target.value)}
          />
        </label>
        <label className="flex min-w-0 flex-col gap-1 text-[11px] text-muted">
          {t("logs.projectId")}
          <Input
            aria-label={t("logs.projectId")}
            value={draft.projectId}
            onChange={(event) => updateField("projectId", event.target.value)}
          />
        </label>
        <label className="flex min-w-0 flex-col gap-1 text-[11px] text-muted">
          {t("logs.workerId")}
          <Input
            aria-label={t("logs.workerId")}
            value={draft.workerId}
            onChange={(event) => updateField("workerId", event.target.value)}
          />
        </label>
        <label className="flex min-w-0 flex-col gap-1 text-[11px] text-muted">
          {t("logs.actorId")}
          <Input
            aria-label={t("logs.actorId")}
            value={draft.actorId}
            onChange={(event) => updateField("actorId", event.target.value)}
          />
        </label>
        <label className="flex min-w-0 flex-col gap-1 text-[11px] text-muted">
          {t("logs.query")}
          <Input
            aria-label={t("logs.query")}
            placeholder={t("logs.queryPlaceholder")}
            value={draft.q}
            onChange={(event) => updateField("q", event.target.value)}
          />
        </label>
        <label className="flex min-w-0 flex-col gap-1 text-[11px] text-muted">
          {t("logs.since")}
          <Input
            aria-label={t("logs.since")}
            placeholder={t("logs.sincePlaceholder")}
            value={draft.since}
            onChange={(event) => updateField("since", event.target.value)}
          />
        </label>
        <div className="col-span-2 flex items-end gap-2 md:col-span-4 xl:col-span-8">
          <Button type="submit" variant="primary" size="xs">
            {t("logs.apply")}
          </Button>
          <Button type="button" variant="secondary" size="xs" onClick={clearFilters}>
            {t("common.clearFilters")}
          </Button>
        </div>
      </form>

      <OpsPanel
        data-testid="logs-list"
        title={t("logs.title")}
        icon={<ScrollText aria-hidden="true" />}
        className="min-h-64 flex-1"
        bodyClassName="flex flex-col p-0"
        actions={
          <span role="status" className="text-[11px] text-muted">
            {t("logs.pagination", { shown: state.items.length })}
          </span>
        }
      >
        {state.loading ? (
          <LoadingState label={t("logs.loading")} />
        ) : state.error ? (
          <ErrorState
            message={localizedError(i18n, state.error)}
            onRetry={() => void loadLogs(undefined, false)}
          />
        ) : state.items.length === 0 ? (
          <EmptyState message={t("logs.empty")} />
        ) : (
          <>
            <LogWindow items={state.items}>
              {(entry) => (
                <>
                  <td className="truncate font-mono text-[11px]">
                    {formatDateTime(entry.timestamp)}
                  </td>
                  <td>
                    <StateBadge
                      state={
                        entry.level === "error"
                          ? "failed"
                          : entry.level === "warn"
                            ? "warning"
                            : entry.level === "debug" || entry.level === "trace"
                              ? "info"
                              : "neutral"
                      }
                      label={t(`logs.level.${entry.level}`)}
                    />
                  </td>
                  <td className="truncate font-mono text-[11px]" title={entry.target}>{entry.target}</td>
                  <td>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        aria-label={`${t("logs.openDetail")}: #${entry.seq}`}
                        onClick={(event) => {
                          trigger.current = event.currentTarget;
                          copyRequest.current++;
                          setCopied(null);
                          setSelected(entry);
                        }}
                        className={cn(
                          "block min-w-0 truncate text-left text-xs text-primary hover:text-link hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                          entry.level === "error" && "text-danger",
                          entry.level === "warn" && "text-warning",
                        )}
                        title={entry.message}
                      >
                        {entry.message || `#${entry.seq}`}
                      </button>
                      {logEntryHasRedaction(entry) ? (
                        <Badge variant="neutral" className="shrink-0">
                          {t("common.redacted")}
                        </Badge>
                      ) : null}
                    </div>
                  </td>
                  <td className="truncate font-mono text-[10px] text-muted" title={entry.request_id}>
                    {entry.request_id ?? t("common.none")}
                  </td>
                </>
              )}
            </LogWindow>
            <div className="flex items-center justify-between gap-2 p-2 text-xs text-muted">
              <span>{state.hasMore ? "" : t("logs.noMore")}</span>
              {state.hasMore && state.nextCursor ? (
                <Button
                  data-log-load-more=""
                  variant="secondary"
                  size="xs"
                  disabled={state.loadingMore}
                  onClick={() => void loadLogs(state.nextCursor, true)}
                >
                  {state.loadingMore ? t("common.loadingMore") : t("logs.loadOlder")}
                </Button>
              ) : null}
            </div>
          </>
        )}
      </OpsPanel>

      <Dialog
        open={selected !== null}
        onOpenChange={(open) => {
          if (!open) setSelected(null);
        }}
      >
        <DialogContent
          className="max-h-[90vh] max-w-2xl grid-cols-1 overflow-auto"
          data-testid="log-detail-dialog"
          closeLabel={t("common.close")}
          onCloseAutoFocus={(event) => {
            if (trigger.current?.isConnected) {
              event.preventDefault();
              trigger.current.focus();
            }
          }}
        >
          <DialogHeader>
            <DialogTitle>
              <span className="inline-flex items-center gap-1.5">
                <FileText aria-hidden="true" className="size-4" />
                {t("logs.detailTitle")}
              </span>
            </DialogTitle>
            <DialogDescription>{t("logs.detailDescription")}</DialogDescription>
          </DialogHeader>
          {selected ? (
            <>
              <div className="flex items-center gap-2">
                <Button variant="secondary" size="xs" onClick={() => void copyDetail()}>
                  <Copy aria-hidden="true" className="size-3" />
                  {t("logs.copy")}
                </Button>
                {copied !== null ? (
                  <span role="status" className={cn("text-[11px]", copied ? "text-success" : "text-danger")}>
                    {t(copied ? "logs.copied" : "logs.copiedFailed")}
                  </span>
                ) : null}
              </div>
              <pre
                tabIndex={0}
                data-slot="logs-json-detail"
                className="m-0 max-h-[60vh] overflow-auto rounded-sm border border-subtle bg-canvas p-2 font-mono text-[11px] leading-relaxed text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
              >
                {JSON.stringify(selected, null, 2)}
              </pre>
            </>
          ) : null}
        </DialogContent>
      </Dialog>
    </div>
  );
}

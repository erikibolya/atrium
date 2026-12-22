import * as React from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Info,
  Loader2,
  RefreshCw,
  XCircle,
} from "lucide-react";
import {
  Badge,
  Button,
  Panel,
  PanelBody,
  PanelHeader,
  cn,
  type BadgeVariant,
} from "@atrium/ui";
import type { OpsI18n, OpsMessageKey } from "../lib/catalog";
import { localizedError } from "../lib/errors";
import { useOpsI18n } from "../lib/i18n";

export function OpsPanel({
  title,
  icon,
  actions,
  description,
  children,
  className,
  bodyClassName,
  "data-testid": testId,
}: {
  title: React.ReactNode;
  icon?: React.ReactNode;
  actions?: React.ReactNode;
  description?: React.ReactNode;
  children: React.ReactNode;
  className?: string;
  bodyClassName?: string;
  "data-testid"?: string;
}) {
  return (
    <Panel bordered data-testid={testId} className={cn("min-h-0 overflow-hidden", className)}>
      <PanelHeader title={title} icon={icon} description={description} actions={actions} />
      <PanelBody className={cn("ops-scroll-region", bodyClassName)}>{children}</PanelBody>
    </Panel>
  );
}

export function LoadingState({ label }: { label: string }) {
  return (
    <div
      role="status"
      aria-live="polite"
      data-slot="ops-loading"
      className="flex items-center gap-2 p-3 text-xs text-secondary"
    >
      <Loader2 aria-hidden="true" className="size-3.5 animate-spin text-brand" />
      <span>{label}</span>
    </div>
  );
}

export function ErrorState({
  message,
  onRetry,
}: {
  message: string;
  onRetry?: () => void;
}) {
  const { t } = useOpsI18n();
  return (
    <div
      role="alert"
      data-slot="ops-error"
      className="m-2 flex flex-wrap items-center gap-2 rounded-sm border border-danger-border bg-danger-bg p-2 text-xs text-danger"
    >
      <AlertTriangle aria-hidden="true" className="size-3.5 shrink-0" />
      <span className="min-w-0 flex-1">{message}</span>
      {onRetry ? (
        <Button variant="secondary" size="xs" onClick={onRetry}>
          <RefreshCw aria-hidden="true" className="size-3" />
          {t("app.retry")}
        </Button>
      ) : null}
    </div>
  );
}

export function EmptyState({ message }: { message: string }) {
  return (
    <div role="status" data-slot="ops-empty" className="p-3 text-xs text-muted">
      {message}
    </div>
  );
}

export function toneForStatus(status: string): BadgeVariant {
  switch (status) {
    case "active":
    case "online":
    case "idle":
    case "succeeded":
    case "success":
    case "done":
    case "ready":
    case "normal":
    case "ok":
    case "verified":
    case "installed":
    case "restarted":
    case "accepted":
    case "used":
      return "success";
    case "busy":
    case "running":
    case "starting":
    case "review":
    case "waiting_for_approval":
    case "degraded":
    case "warning":
    case "requested":
    case "pending":
    case "expired":
      return "warning";
    case "failed":
    case "critical":
    case "revoked":
    case "denied":
    case "failure":
    case "offline":
      return "danger";
    case "draining":
    case "updating":
    case "paused":
    case "stopped":
    case "info":
      return "info";
    default:
      return "neutral";
  }
}

export function StateIcon({ state }: { state: string }) {
  if (["critical", "failed", "offline", "revoked", "denied", "failure"].includes(state)) {
    return <XCircle aria-hidden="true" className="size-3" />;
  }
  if (
    [
      "warning",
      "degraded",
      "draining",
      "updating",
      "paused",
      "stopped",
      "waiting_for_approval",
      "requested",
      "pending",
      "expired",
    ].includes(state)
  ) {
    return <AlertTriangle aria-hidden="true" className="size-3" />;
  }
  if (
    [
      "normal",
      "success",
      "succeeded",
      "active",
      "ready",
      "done",
      "ok",
      "verified",
      "installed",
      "restarted",
      "accepted",
      "used",
    ].includes(state)
  ) {
    return <CheckCircle2 aria-hidden="true" className="size-3" />;
  }
  return <Info aria-hidden="true" className="size-3" />;
}

export function StateBadge({
  state,
  label,
  className,
}: {
  state: string;
  label: string;
  className?: string;
}) {
  return (
    <Badge
      variant={toneForStatus(state)}
      data-slot="ops-state-badge"
      data-state={state}
      className={className}
    >
      <StateIcon state={state} />
      <span>{label}</span>
    </Badge>
  );
}

const STATUS_KEYS: Record<string, OpsMessageKey> = {
  active: "status.active",
  paused: "status.paused",
  draining: "status.draining",
  stopped: "status.stopped",
  idle: "status.idle",
  busy: "status.busy",
  updating: "status.updating",
  degraded: "status.degraded",
  offline: "status.offline",
  revoked: "status.revoked",
  starting: "status.starting",
  running: "status.running",
  waiting_for_approval: "status.waiting_for_approval",
  succeeded: "status.succeeded",
  failed: "status.failed",
  cancelled: "status.cancelled",
  completed: "status.completed",
  ready: "status.ready",
  review: "status.review",
  blocked: "status.blocked",
  done: "status.done",
  backlog: "status.backlog",
  requested: "status.requested",
  verified: "status.verified",
  installed: "status.installed",
  restarted: "status.restarted",
  pending: "status.pending",
  used: "status.used",
  accepted: "status.accepted",
  expired: "status.expired",
};

export function statusLabel(t: OpsI18n["t"], status: string): string {
  const key = STATUS_KEYS[status];
  return key ? t(key) : status;
}

export function KeyValue({
  label,
  children,
  mono,
}: {
  label: React.ReactNode;
  children: React.ReactNode;
  mono?: boolean;
}) {
  return (
    <div className="grid grid-cols-1 sm:grid-cols-[minmax(7.5rem,auto)_minmax(0,1fr)] gap-x-2 gap-y-0.5 py-0.5 text-xs wrap-anywhere">
      <dt className="text-muted">{label}</dt>
      <dd className={cn("min-w-0 break-words text-primary", mono && "font-mono text-[11px]")}>
        {children}
      </dd>
    </div>
  );
}

export function MetricTile({
  label,
  value,
  hint,
  tone,
}: {
  label: React.ReactNode;
  value: React.ReactNode;
  hint?: React.ReactNode;
  tone?: "default" | "success" | "warning" | "danger" | "info";
}) {
  const toneClass =
    tone === "success"
      ? "border-success-border"
      : tone === "warning"
        ? "border-warning-border"
        : tone === "danger"
          ? "border-danger-border"
          : tone === "info"
            ? "border-info-border"
            : "border-subtle";
  return (
    <div
      data-slot="ops-metric"
      className={cn(
        "min-w-0 rounded-sm border bg-panel-raised px-2 py-1.5",
        toneClass,
      )}
    >
      <div className="truncate text-[11px] uppercase tracking-wide text-muted">{label}</div>
      <div className="truncate font-mono text-sm font-semibold text-primary">{value}</div>
      {hint ? <div className="truncate text-[11px] text-secondary">{hint}</div> : null}
    </div>
  );
}

export function ErrorOrLoading({
  loading,
  error,
  onRetry,
  loadingLabel,
  children,
}: {
  loading: boolean;
  error: unknown;
  onRetry: () => void;
  loadingLabel: string;
  children: React.ReactNode;
}) {
  const i18n = useOpsI18n();
  if (loading) return <LoadingState label={loadingLabel} />;
  if (error) {
    return <ErrorState message={localizedError(i18n, error)} onRetry={onRetry} />;
  }
  return <>{children}</>;
}

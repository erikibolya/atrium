import * as React from "react";
import {
  ArrowLeft,
  CheckCircle2,
  CircleAlert,
  FileText,
  Loader2,
  Network,
  ShieldCheck,
  WifiOff,
} from "lucide-react";
import {
  Badge,
  Button,
  Panel,
  PanelBody,
  PanelFooter,
  PanelHeader,
  cn,
  type BadgeVariant,
} from "@atrium/ui";

import { translateBrief, type BriefMessageKey } from "./catalog";
import type {
  BriefAuthStatus,
  BriefConnectionStatus,
  BriefLocale,
  BriefProjectContext,
} from "./types";

export interface BriefModuleProps {
  /** Auth phase from the desktop shell; defaults to signed out so the gate is fail-closed. */
  authStatus?: BriefAuthStatus;
  /** Realtime connection state from the shell. */
  connection?: BriefConnectionStatus;
  /** Project context indicator when the shell has a selected project available. */
  project?: BriefProjectContext | null;
  locale?: BriefLocale;
  version?: string;
  /** Optional shell slot rendered beside the header badges (e.g. shared status pill). */
  connectionSlot?: React.ReactNode;
  onBackToHub?: () => void;
  className?: string;
}

const CONNECTION_KEYS: Record<BriefConnectionStatus, BriefMessageKey> = {
  online: "brief.connection.online",
  offline: "brief.connection.offline",
  reconnecting: "brief.connection.reconnecting",
  unknown: "brief.connection.unknown",
};

const CONNECTION_TONE: Record<BriefConnectionStatus, BadgeVariant> = {
  online: "success",
  offline: "danger",
  reconnecting: "warning",
  unknown: "neutral",
};

const CONNECTION_DOT: Record<BriefConnectionStatus, string> = {
  online: "bg-success",
  offline: "bg-danger",
  reconnecting: "bg-warning",
  unknown: "bg-muted",
};

export function BriefModule({
  authStatus = "signed_out",
  connection = "unknown",
  project = null,
  locale = "en",
  version = "0.1.0",
  connectionSlot,
  onBackToHub,
  className,
}: BriefModuleProps) {
  const t = (key: BriefMessageKey, params?: Record<string, string | number>) =>
    translateBrief(locale, key, params);
  React.useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.lang = locale === "cs" ? "cs" : "en";
    }
  }, [locale]);
  const authenticated = authStatus === "authenticated";
  const offline = authStatus === "offline" || (authenticated && connection === "offline");
  const connectionLabel = t(CONNECTION_KEYS[connection] ?? "brief.connection.unknown");
  const connectionTone = CONNECTION_TONE[connection] ?? "neutral";

  return (
    <div
      data-brief-module="brief"
      data-brief-locale={locale}
      data-brief-auth={authStatus}
      className={cn(
        "flex h-full min-h-0 min-w-0 flex-1 flex-col bg-window text-primary",
        className,
      )}
    >
      <header className="flex h-9 shrink-0 items-center gap-2 border-b border-subtle bg-toolbar px-2.5">
        <span
          data-slot="brief-brand-mark"
          className="inline-flex size-5 shrink-0 items-center justify-center rounded-sm bg-brand text-on-brand"
        >
          <FileText className="size-3" aria-hidden="true" />
        </span>
        <h1 className="shrink-0 text-sm font-semibold text-primary">{t("brief.title")}</h1>
        <span className="hidden min-w-0 truncate text-[11px] text-muted lg:inline">
          {t("brief.subtitle")}
        </span>
        <div className="ml-auto flex shrink-0 items-center gap-1.5">
          {connectionSlot}
          <span
            role="status"
            aria-label={t("brief.connection.aria")}
            data-connection-state={connection}
            className="inline-flex h-6 items-center gap-1 rounded-full border border-default bg-panel-raised px-2 text-[11px] text-secondary"
          >
            <span
              aria-hidden="true"
              className={cn("size-1.5 rounded-full", CONNECTION_DOT[connection] ?? "bg-muted")}
            />
            {connectionLabel}
          </span>
          <Badge variant="outline">{t("brief.phaseBadge")}</Badge>
        </div>
      </header>

      <main
        aria-label={t("brief.region")}
        className="flex min-h-0 flex-1 items-center justify-center overflow-auto bg-canvas p-4"
      >
        {authStatus === "loading" ? (
          <Panel bordered className="w-full max-w-xl" data-brief-state="loading">
            <PanelBody className="flex items-center justify-center gap-2 p-6 text-xs text-secondary">
              <Loader2 className="size-3.5 animate-spin text-brand" aria-hidden="true" />
              <span role="status">{t("brief.title")}</span>
            </PanelBody>
          </Panel>
        ) : !authenticated ? (
          <Panel
            bordered
            className={cn(
              "w-full max-w-md border-danger-border",
              offline && "border-warning-border",
            )}
            data-brief-state={offline ? "offline" : "signed_out"}
          >
            <PanelBody className="space-y-3 p-4">
              <div className="flex items-start gap-2.5">
                <span
                  className={cn(
                    "inline-flex size-8 shrink-0 items-center justify-center rounded-md border",
                    offline
                      ? "border-warning-border bg-warning-bg text-warning"
                      : "border-danger-border bg-danger-bg text-danger",
                  )}
                >
                  {offline ? (
                    <WifiOff className="size-4" aria-hidden="true" />
                  ) : (
                    <ShieldCheck className="size-4" aria-hidden="true" />
                  )}
                </span>
                <div className="min-w-0">
                  <h2 role="alert" className="text-sm font-semibold text-primary">
                    {offline ? t("brief.offline.title") : t("brief.auth.title")}
                  </h2>
                  <p className="mt-1 text-xs leading-relaxed text-secondary">
                    {offline ? t("brief.offline.body") : t("brief.auth.body")}
                  </p>
                </div>
              </div>
              <p className="rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-[11px] text-muted">
                {t("brief.noDataNote")}
              </p>
              <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 border-t border-subtle pt-2 text-[11px]">
                <dt className="text-muted">{t("brief.gate.connectionLabel")}</dt>
                <dd className="text-right text-secondary">{connectionLabel}</dd>
                <dt className="text-muted">{t("brief.gate.version")}</dt>
                <dd className="text-right font-mono text-secondary">{version}</dd>
              </dl>
            </PanelBody>
          </Panel>
        ) : (
          <Panel
            bordered
            className="w-full max-w-xl overflow-hidden"
            data-brief-state="placeholder"
          >
            <PanelHeader
              icon={<FileText aria-hidden="true" />}
              title={t("brief.placeholder.title")}
              actions={<Badge variant="brand">{t("brief.phaseBadge")}</Badge>}
            />
            <PanelBody className="space-y-3 p-4">
              <p className="text-xs leading-relaxed text-secondary">
                {t("brief.placeholder.body")}
              </p>
              <section
                aria-label={t("brief.planned.heading")}
                className="space-y-1.5 rounded-sm border border-subtle bg-panel-raised p-2.5"
              >
                <h2 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                  {t("brief.planned.heading")}
                </h2>
                <ul role="list" className="space-y-1.5">
                  {(
                    [
                      "brief.planned.1",
                      "brief.planned.2",
                      "brief.planned.3",
                    ] as const
                  ).map((key) => (
                    <li
                      key={key}
                      className="flex items-start gap-1.5 text-xs leading-snug text-secondary"
                    >
                      {key === "brief.planned.2" ? (
                        <Network className="mt-0.5 size-3.5 shrink-0 text-brand" aria-hidden="true" />
                      ) : (
                        <CheckCircle2
                          className="mt-0.5 size-3.5 shrink-0 text-brand"
                          aria-hidden="true"
                        />
                      )}
                      <span>{t(key)}</span>
                    </li>
                  ))}
                </ul>
              </section>
              <p
                role="note"
                className="flex items-start gap-1.5 rounded-sm border border-info-border bg-info-bg px-2 py-1.5 text-[11px] text-info"
              >
                <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
                <span>{t("brief.noDataNote")}</span>
              </p>
              <p className="text-[11px] text-muted">{t("brief.keyboardHint")}</p>
              <div className="flex flex-wrap items-center gap-2">
                {onBackToHub ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={onBackToHub}
                    className="motion-reduce:transition-none"
                  >
                    <ArrowLeft className="size-3.5" aria-hidden="true" />
                    {t("brief.backToHub")}
                  </Button>
                ) : null}
              </div>
            </PanelBody>
            <PanelFooter className="flex-wrap" aria-label={t("brief.status.label")}>
              <span className="inline-flex items-center gap-1.5">
                <span
                  aria-hidden="true"
                  className={cn(
                    "size-1.5 rounded-full",
                    CONNECTION_DOT[connection] ?? "bg-muted",
                  )}
                />
                <Badge variant={connectionTone}>{connectionLabel}</Badge>
              </span>
              <span className="min-w-0 truncate text-[11px] text-muted">
                {t("brief.project.label")}:{" "}
                {project ? t("brief.project.current", { project: project.name }) : t("brief.project.none")}
              </span>
              <span className="font-mono text-[11px] text-muted">
                {t("brief.status.version", { version })}
              </span>
            </PanelFooter>
          </Panel>
        )}
      </main>
    </div>
  );
}

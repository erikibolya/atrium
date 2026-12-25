import * as React from "react";
import { AlertTriangle, Bell, CheckCheck, Inbox, Loader2, RefreshCw, X } from "lucide-react";
import { Button, IconButton, cn } from "@atrium/ui";

import { useI18n } from "../../lib/i18n";
import type { NotificationsState } from "../../lib/notifications/store";
import type { NotificationView } from "../../lib/notifications/types";

export interface NotificationBellProps {
  unreadCount: number;
  open: boolean;
  onToggle: () => void;
}

export function NotificationBell({ unreadCount, open, onToggle }: NotificationBellProps) {
  const { t } = useI18n();
  const label =
    unreadCount > 0
      ? t("shell.notifications.label", { count: unreadCount })
      : t("shell.notifications.none");
  return (
    <span className="relative inline-flex">
      <IconButton
        label={label}
        variant="ghost"
        size="md"
        aria-expanded={open}
        aria-haspopup="dialog"
        data-slot="notification-bell"
        className={cn("relative", open && "bg-hover text-primary")}
        onClick={onToggle}
      >
        <Bell aria-hidden="true" />
        {unreadCount > 0 ? (
          <span
            aria-hidden="true"
            data-slot="notification-badge"
            className="absolute -right-0.5 -top-0.5 inline-flex min-w-3.5 items-center justify-center rounded-full bg-brand px-1 text-[9px] font-semibold leading-3.5 text-on-brand"
          >
            {unreadCount > 99 ? "99+" : unreadCount}
          </span>
        ) : null}
      </IconButton>
    </span>
  );
}

export interface NotificationCenterProps {
  unreadCount?: number;
  signIns?: React.ReactNode;
  state: NotificationsState;
  onMarkRead: (notificationId: string) => void;
  onMarkAllRead: () => void;
  onOpen: (item: NotificationView) => void;
  onRetry: () => void;
  onClose: () => void;
}

export function NotificationCenter({
  signIns,
  state,
  unreadCount = state.unreadCount,
  onMarkRead,
  onMarkAllRead,
  onOpen,
  onRetry,
  onClose,
}: NotificationCenterProps) {
  const { t, formatDate } = useI18n();
  const titleId = React.useId();
  const panelRef = React.useRef<HTMLElement>(null);

  React.useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [onClose]);

  return (
    <>
      <button
        type="button"
        aria-label={t("shell.notifications.center")}
        tabIndex={-1}
        className="fixed inset-0 z-20 cursor-default bg-transparent"
        onClick={onClose}
      />
      <section
        ref={panelRef}
        role="dialog"
        aria-modal="false"
        aria-labelledby={titleId}
        data-slot="notification-center"
        className="absolute right-2 top-9 z-30 w-80 overflow-hidden rounded-md border border-default bg-overlay text-primary shadow-[var(--atrium-shadow-modal)]"
      >
        <header className="flex items-center gap-2 border-b border-subtle bg-panel-raised px-2.5 py-2">
          <h2 id={titleId} className="text-xs font-semibold text-primary">
            {t("shell.notifications.none")}
          </h2>
          {unreadCount > 0 ? (
            <span className="rounded-full border border-brand bg-selected px-1.5 py-0.5 text-[10px] font-medium text-primary">
              {unreadCount}
            </span>
          ) : null}
          <div className="ml-auto flex items-center gap-1">
            <Button
              variant="ghost"
              size="xs"
              disabled={state.unreadCount === 0}
              onClick={onMarkAllRead}
            >
              <CheckCheck className="size-3" aria-hidden="true" />
              {t("shell.notifications.markAll")}
            </Button>
            <IconButton
              label={t("settings.close")}
              variant="ghost"
              size="xs"
              onClick={onClose}
            >
              <X aria-hidden="true" />
            </IconButton>
          </div>
        </header>

        {state.needsAttentionCount > 0 ? (
          <div
            data-slot="needs-attention-summary"
            className="flex items-center gap-1.5 border-b border-warning-border bg-warning-bg px-2.5 py-1.5 text-[11px] text-warning"
          >
            <AlertTriangle className="size-3.5 shrink-0" aria-hidden="true" />
            {t("shell.notifications.needsAttention", { count: state.needsAttentionCount })}
          </div>
        ) : null}

        <div className="max-h-80 overflow-y-auto">
          {signIns}
          {state.status === "loading" && state.items.length === 0 ? (
            <p
              role="status"
              className="flex items-center justify-center gap-2 px-3 py-6 text-xs text-secondary"
            >
              <Loader2 className="size-3.5 animate-spin text-brand" aria-hidden="true" />
              {t("shell.notifications.loading")}
            </p>
          ) : state.status === "error" ? (
            <div role="alert" className="flex flex-col items-center gap-2 px-3 py-6 text-xs text-secondary">
              <p>{t("shell.notifications.error")}</p>
              <Button variant="secondary" size="xs" onClick={onRetry}>
                <RefreshCw className="size-3" aria-hidden="true" />
                {t("shell.notifications.retry")}
              </Button>
            </div>
          ) : state.items.length === 0 ? !signIns && (
            <div className="flex flex-col items-center gap-1.5 px-3 py-8 text-xs text-muted">
              <Inbox className="size-4" aria-hidden="true" />
              <p>{t("shell.notifications.empty")}</p>
            </div>
          ) : (
            <ul role="list" aria-label={t("shell.notifications.center")}>
              {state.items.map((item) => (
                <li
                  key={item.id}
                  data-slot="notification-row"
                  data-unread={item.read_at ? "false" : "true"}
                  className={cn(
                    "flex items-start gap-2 border-b border-subtle px-2.5 py-2 last:border-b-0",
                    !item.read_at ? "bg-panel-raised" : "bg-overlay",
                  )}
                >
                  <span
                    aria-hidden="true"
                    className={cn(
                      "mt-1.5 size-1.5 shrink-0 rounded-full",
                      item.read_at ? "bg-muted" : "bg-brand",
                    )}
                  />
                  <button
                    type="button"
                    aria-label={`${t("shell.notifications.open")}: ${item.title}`}
                    onClick={() => onOpen(item)}
                    className="min-w-0 flex-1 rounded-sm text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                  >
                    <span className="block text-xs font-medium text-primary">{item.title}</span>
                    {item.summary ? (
                      <span className="mt-0.5 block text-[11px] leading-snug text-secondary">
                        {item.summary}
                      </span>
                    ) : null}
                    <span className="mt-1 block text-[10px] text-muted">
                      {formatDate(item.created_at)}
                    </span>
                  </button>
                  {!item.read_at ? (
                    <Button
                      variant="ghost"
                      size="xs"
                      className="shrink-0 text-[10px]"
                      onClick={() => onMarkRead(item.id)}
                    >
                      {t("shell.notifications.markRead")}
                    </Button>
                  ) : null}
                </li>
              ))}
            </ul>
          )}
        </div>
      </section>
    </>
  );
}

import * as React from "react";
import { CircleCheck, Download, LoaderCircle, RefreshCw } from "lucide-react";
import {
  Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle,
} from "@atrium/ui";

import { version as desktopVersion } from "../../../package.json";
import { toApiErrorPayload } from "../../lib/api/errors";
import { useI18n } from "../../lib/i18n";
import { SETTINGS_EVENTS, type DesktopUpdateCheck, type NativeBridge } from "../../lib/runtime/types";
import type { WindowLabel } from "../window";

interface UpdateActions {
  check(): void;
  isRestarting(): boolean;
  setDraftDirty(dirty: boolean): void;
}

const UpdateContext = React.createContext<UpdateActions | null>(null);
const RECONCILE_MS = 30_000;
const UPDATE_ERROR_CODE = /^update_[a-z_]{1,48}$/;

export function useDesktopUpdates() {
  const actions = React.useContext(UpdateContext);
  if (!actions) throw new Error("Missing DesktopUpdates provider");
  return actions;
}

const errorMessages: Record<string, string> = {
  update_network: "updates.network",
  update_expired: "updates.expired",
  update_busy: "updates.busy",
  update_work_pending: "updates.pending",
  update_unconfigured: "updates.unconfigured",
  update_unknown_platform: "updates.platform",
  update_install_failed: "updates.installFailed",
};

function failureCode(error: unknown) {
  const { code } = toApiErrorPayload(error);
  return UPDATE_ERROR_CODE.test(code) ? code : "update_unavailable";
}

// Editors in portals are outside the shell's navigation guard. A modal must
// be closed first; inline editors expose only a flag, never their contents.
function editorPending() {
  return document.querySelector(
    '[data-update-pending="true"], [role="alertdialog"], ' +
    '[role="dialog"]:not([data-update-dialog]):not([data-slot="settings-dialog"])',
  ) !== null;
}

/** Available in the tray before sign-in. Only Rust holds the release, key and download URLs. */
export function DesktopUpdates({ native, windowLabel, children }: {
  native: NativeBridge;
  windowLabel: WindowLabel;
  children: React.ReactNode;
}) {
  const { t, formatNumber } = useI18n();
  const [open, setOpen] = React.useState(false);
  const [result, setResult] = React.useState<DesktopUpdateCheck | null>(null);
  const [error, setError] = React.useState("");
  const [confirmed, setConfirmed] = React.useState(false);
  const [installing, setInstalling] = React.useState(false);
  const [draftDirty, setDraftDirty] = React.useState(false);
  const [pendingAtCheck, setPendingAtCheck] = React.useState(false);
  const [preparing, setPreparing] = React.useState<string | null>(null);
  const restartId = React.useRef<string | null>(null);
  const finishedRestarts = React.useRef(new Set<string>());
  const reconcileInstall = React.useRef<(() => void) | null>(null);
  const sequence = React.useRef(0);
  const busy = React.useRef(false);
  const discovery = React.useRef<Promise<DesktopUpdateCheck> | null>(null);
  const dirty = React.useRef(false);
  const returnFocus = React.useRef<HTMLElement | null>(null);

  React.useLayoutEffect(() => { dirty.current = draftDirty; }, [draftDirty]);

  // Only an installed Linux Hub opts in. Keep routine checks silent and leave
  // focus alone if the user started editing while the metadata was in flight.
  React.useEffect(() => {
    if (windowLabel !== "hub") return;
    let active = true;
    const request = sequence.current;
    const idle = () => active && sequence.current === request && !busy.current && !restartId.current;
    void native.updaterStatus().then(async (status) => {
      if (!idle() || !status.configured || !status.check_on_startup) return;
      const pending = native.updaterCheck(true);
      discovery.current = pending;
      try {
        const response = await pending;
        if (!idle() || !response.configured || response.status !== "update_available" || !response.offer ||
            dirty.current || editorPending() || document.querySelector('[role="dialog"]') ||
            document.activeElement?.matches('input, textarea, select, [contenteditable="true"]')) return;
        returnFocus.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
        setResult(response);
        setConfirmed(false);
        setOpen(true);
      } finally {
        if (discovery.current === pending) discovery.current = null;
      }
    }).catch(() => { /* An explicit check still reports network and signature errors. */ });
    return () => { active = false; discovery.current = null; };
  }, [native, windowLabel]);

  const check = React.useCallback(() => {
    if (busy.current || restartId.current) return;
    busy.current = true;
    const request = ++sequence.current;
    if (document.activeElement instanceof HTMLElement && !document.activeElement.closest("[data-update-dialog]")) {
      returnFocus.current = document.activeElement;
    }
    setOpen(true);
    setPendingAtCheck(editorPending());
    setResult(null);
    setConfirmed(false);
    setError("");
    void (discovery.current ?? native.updaterCheck())
      .then((response) => {
        if (sequence.current === request) setResult(response);
      })
      .catch((cause) => {
        if (sequence.current === request) setError(failureCode(cause));
      })
      .finally(() => {
        if (sequence.current === request) busy.current = false;
      });
  }, [native]);

  const finishRestart = React.useCallback((id: string) => {
    finishedRestarts.current.add(id);
    if (restartId.current === id) {
      restartId.current = null;
      setPreparing(null);
    }
  }, []);

  React.useEffect(() => {
    let active = true;
    const listeners = [
      native.onEvent<string>(SETTINGS_EVENTS.prepareUpdate, (id) => {
        if (active && typeof id === "string" && id && !restartId.current && !finishedRestarts.current.has(id)) {
          restartId.current = id;
          setPreparing(id);
        }
      }),
      native.onEvent<string>(SETTINGS_EVENTS.finishUpdate, (id) => {
        if (!active || typeof id !== "string" || !id || finishedRestarts.current.has(id)) return;
        finishRestart(id);
        reconcileInstall.current?.();
      }),
    ];
    if (windowLabel === "hub") {
      listeners.push(native.onEvent(SETTINGS_EVENTS.checkUpdates, () => { if (active) check(); }));
    }
    return () => {
      active = false;
      sequence.current++;
      for (const listener of listeners) void listener.then((dispose) => dispose()).catch(() => undefined);
    };
  }, [check, finishRestart, native, windowLabel]);

  // The Capture paste handler and workspace shortcuts listen on window, outside
  // Radix focus management. Suspend them before acknowledging the freeze.
  React.useLayoutEffect(() => {
    if (!open && !preparing) return;
    const block = (event: Event) => {
      if (!preparing && !installing && event.target instanceof Element &&
          event.target.closest("[data-update-dialog]")) return;
      event.preventDefault();
      event.stopImmediatePropagation();
    };
    const events = ["keydown", "paste", "drop", "beforeinput"];
    for (const name of events) window.addEventListener(name, block, true);
    return () => {
      for (const name of events) window.removeEventListener(name, block, true);
    };
  }, [open, preparing, installing]);

  // Acknowledge only after this window has rendered the modal. The native side
  // requires a reply from every window, including hidden Brief and Capture editors.
  React.useEffect(() => {
    if (!preparing) return;
    const ready = !draftDirty && !editorPending();
    const acknowledge = () => {
      if (restartId.current !== preparing) return;
      void native.updaterReady(preparing, ready).catch((cause) => {
        if (restartId.current !== preparing || failureCode(cause) !== "update_expired") return;
        finishRestart(preparing);
        reconcileInstall.current?.();
      });
    };
    acknowledge();
    // Native accepts duplicate replies throughout installer handoff. If finish-update
    // is lost, repeat the vote until native confirms the request has expired.
    const timer = window.setInterval(acknowledge, RECONCILE_MS);
    return () => window.clearInterval(timer);
  }, [native, preparing, draftDirty, finishRestart]);

  // A download can fail before prepare-update. Retry even when a previous
  // lookup never replied. Time passing says nothing about a slow installer.
  React.useEffect(() => {
    if (!installing) return;
    const timer = window.setInterval(() => reconcileInstall.current?.(), RECONCILE_MS);
    return () => {
      window.clearInterval(timer);
      reconcileInstall.current = null;
    };
  }, [installing]);

  const actions = React.useMemo(() => ({
    check, setDraftDirty, isRestarting: () => restartId.current !== null,
  }), [check]);
  const locked = installing || Boolean(preparing);
  const pending = draftDirty || pendingAtCheck;
  const offer = result?.configured && result.status === "update_available" ? result.offer : null;
  const install = async () => {
    if (!offer || !confirmed || pending || busy.current || locked) return;
    if (editorPending()) {
      setPendingAtCheck(true);
      setConfirmed(false);
      return;
    }
    busy.current = true;
    setInstalling(true);
    // Rust issues a fresh, one-shot offer per check. Also compare the local
    // attempt so a late command or lookup cannot settle a subsequent install.
    const complete = (code: string, requestId?: string | null) => {
      if (reconcileInstall.current !== reconcile) return;
      reconcileInstall.current = null;
      if (requestId) finishRestart(requestId);
      setError(code);
      setInstalling(false);
      setConfirmed(false);
      busy.current = false;
    };
    const reconcile = () => {
      void native.updaterInstallResult(offer.id).then((outcome) => {
        if (outcome?.offer_id === offer.id && UPDATE_ERROR_CODE.test(outcome.code)) {
          complete(outcome.code, outcome.request_id);
        }
      }).catch(() => { /* An interrupted lookup is not a terminal result. */ });
    };
    reconcileInstall.current = reconcile;
    try {
      await native.updaterInstall(offer.id);
      // Success exits (NSIS) or replaces (Linux) this process.
      complete("update_install_failed");
    } catch (cause) {
      if (reconcileInstall.current !== reconcile) return;
      const { code, request_id } = toApiErrorPayload(cause);
      if (UPDATE_ERROR_CODE.test(code)) complete(code, request_id);
      else reconcile();
    }
  };
  const close = () => {
    if (locked) return;
    sequence.current++;
    busy.current = false;
    setOpen(false);
  };

  return (
    <UpdateContext.Provider value={actions}>
      {children}
      <Dialog open={open || Boolean(preparing)} onOpenChange={(value) => { if (!value) close(); }}>
        <DialogContent
          data-update-dialog=""
          className="max-h-[85vh] overflow-y-auto"
          showCloseButton={false}
          onKeyDown={(event) => {
            if (event.ctrlKey || event.metaKey) event.stopPropagation();
          }}
          onCloseAutoFocus={(event) => {
            if (returnFocus.current?.isConnected) {
              event.preventDefault();
              returnFocus.current.focus();
            }
          }}
        >
          <DialogHeader>
            <DialogTitle>{t("shell.toast.checkUpdates")}</DialogTitle>
            <DialogDescription>
              {t("updates.installed", { version: result?.current_version ?? desktopVersion })}
              {result ? ` · ${t(result.channel === "dev" ? "updates.dev" : "updates.stable")}` : ""}
            </DialogDescription>
          </DialogHeader>
          {locked || (!error && !result) ? (
            <p role="status" className="flex items-center gap-2 text-sm text-secondary">
              <LoaderCircle aria-hidden="true" className="size-4 motion-safe:animate-spin" />
              {t(preparing ? "updates.preparing" : installing ? "updates.installing" : "updates.checking")}
            </p>
          ) : error ? (
            <div role="alert" className="space-y-1 text-sm text-danger">
              <p>{t(errorMessages[error] ?? (error === "update_unavailable" ? "updates.unavailable" : "updates.rejected"))}</p>
              <code className="text-xs text-muted">{error}</code>
            </div>
          ) : !result?.configured ? (
            <p role="status" className="text-sm text-secondary">{t("updates.unconfigured")}</p>
          ) : offer ? (
            <>
              <div className="space-y-2 rounded-sm border border-subtle bg-panel-raised p-3">
                <p className="flex items-center gap-2 text-sm font-medium">
                  <Download aria-hidden="true" className="size-4 text-brand" />
                  {t("updates.available", { version: offer.version, size: formatNumber(Math.ceil(offer.size_bytes / 1024)) })}
                </p>
                {offer.notes && <p className="max-h-48 overflow-auto whitespace-pre-wrap break-words text-xs text-secondary">{offer.notes}</p>}
              </div>
              {pending ? (
                <p role="alert" className="text-sm text-warning">{t("updates.pending")}</p>
              ) : (
                <label className="flex items-start gap-2 text-xs text-secondary">
                  <input type="checkbox" className="accent-brand" checked={confirmed}
                    onChange={(event) => setConfirmed(event.target.checked)} />
                  {t("updates.confirm")}
                </label>
              )}
            </>
          ) : (
            <p role="status" className="flex items-center gap-2 text-sm">
              <CircleCheck aria-hidden="true" className="size-4 text-success" />
              {t(result.status === "updater_current" ? "updates.current" : "updates.unavailable")}
            </p>
          )}
          {!locked && (
            <DialogFooter>
              <Button variant="secondary" onClick={close}>{t("settings.close")}</Button>
              {error ? (
                <Button variant="primary" onClick={check}>
                  <RefreshCw aria-hidden="true" />{t("updates.retry")}
                </Button>
              ) : offer ? (
                <Button variant="primary" disabled={!confirmed || pending} onClick={() => void install()}>
                  <Download aria-hidden="true" />{t("updates.install")}
                </Button>
              ) : null}
            </DialogFooter>
          )}
        </DialogContent>
      </Dialog>
    </UpdateContext.Provider>
  );
}

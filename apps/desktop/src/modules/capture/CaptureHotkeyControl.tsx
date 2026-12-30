import * as React from "react";
import { Button } from "@atrium/ui";
import { toCaptureApiError } from "./errors";
import { useCaptureI18n } from "./i18n";
import { CAPTURE_HOTKEY } from "./provider";
import type { CaptureHotkey, HotkeyStatus } from "./types";

type HotkeyAction = "retryRelease" | "enable" | "disable";

function actionFor(status: HotkeyStatus): HotkeyAction | null {
  if (!status.supported) return null;
  if (status.error === "hotkey_release_pending") return "retryRelease";
  if (status.accelerator === CAPTURE_HOTKEY) return "disable";
  return status.accelerator === null ? "enable" : null;
}

export function CaptureHotkeyControl({ hotkey }: { hotkey: CaptureHotkey }) {
  const { t } = useCaptureI18n();
  const hint = React.useId();
  const [status, setStatus] = React.useState<HotkeyStatus | null>(null);
  const [busy, setBusy] = React.useState(true);
  const generation = React.useRef(0);
  const changing = React.useRef(false);

  const refresh = React.useCallback(async (expected?: HotkeyAction) => {
    // A mutation always ends with a fresh read, including when focus returns mid-command.
    if (changing.current) return;
    const request = ++generation.current;
    changing.current = expected !== undefined;
    setBusy(true);
    try {
      let current = await hotkey.status();
      if (request !== generation.current) return;
      // Both a pending release and a free shortcut have a null accelerator.
      // Never reinterpret an old click after another window changes state.
      if (expected !== undefined && actionFor(current) === expected) {
        let failure: string | null = null;
        try {
          if (expected === "enable") await hotkey.register();
          else await hotkey.unregister();
        } catch (error) {
          failure = toCaptureApiError(error).code;
        }
        current = await hotkey.status();
        if (failure && !current.error) current = { ...current, error: failure };
      }
      if (request === generation.current) setStatus(current);
    } catch {
      if (request === generation.current) setStatus(null);
    } finally {
      if (request === generation.current) {
        changing.current = false;
        setBusy(false);
      }
    }
  }, [hotkey]);

  React.useEffect(() => {
    const read = () => { void refresh(); };
    read();
    window.addEventListener("focus", read);
    return () => {
      ++generation.current;
      changing.current = false;
      window.removeEventListener("focus", read);
    };
  }, [refresh]);

  if (!status || !status.supported) {
    return <div role="status" className="flex flex-wrap items-center gap-2 text-xs text-secondary">
      {(!busy || status) && t("capture.error.hotkey")}
      {!status && !busy && <Button size="xs" variant="secondary" onClick={() => void refresh()}>
        {t("capture.hotkey.retry")}
      </Button>}
    </div>;
  }
  const action = actionFor(status);
  if (action === "retryRelease") {
    return <div className="flex flex-wrap items-center gap-2 text-xs text-secondary">
      <span id={hint} role="alert" className="flex-1 basis-56 text-danger">
        {t("capture.hotkey.releasePending")}
      </span>
      <Button size="xs" variant="secondary" aria-describedby={hint} disabled={busy}
        onClick={() => void refresh(action)}>
        {t("capture.hotkey.retryRelease")}
      </Button>
    </div>;
  }
  if (!action) {
    return <p role="status" className="break-all text-xs text-secondary">
      {t("capture.status.hotkey", { hotkey: status.accelerator! })}
    </p>;
  }
  const active = action === "disable";
  return (
    <div className="flex flex-wrap items-center gap-2 text-xs text-secondary">
      <Button size="xs" className="h-auto whitespace-normal py-1" variant={active ? "primary" : "secondary"} aria-pressed={active}
        aria-describedby={hint} disabled={busy} onClick={() => void refresh(action)}>
        {t("capture.hotkey.label", { hotkey: CAPTURE_HOTKEY })}
        <span aria-hidden="true">{t(active ? "capture.hotkey.on" : "capture.hotkey.off")}</span>
      </Button>
      <span id={hint} className="flex-1 basis-56">{t("capture.hotkey.hint")}</span>
      {status.error && <span role="alert" className="text-danger">
        {t(status.error === "hotkey_conflict" ? "capture.hotkey.conflict" : "capture.error.hotkey")}
      </span>}
    </div>
  );
}

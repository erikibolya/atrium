import { useId, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger, Input,
} from "@atrium/ui";
import { queryKeys } from "../../lib/events/reconcile";
import { localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import type { HubApi, ReadyHoldView } from "./types";

type Props = {
  api: HubApi;
  projectId: string;
  projectName: string;
  hold: ReadyHoldView;
};

// Keep the project, revision and displayed count the user reviewed. A realtime
// update must never silently change the target of an open confirmation.
export function ResumeProjectQueue({ api, projectId, projectName, hold }: Props) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const client = useQueryClient();
  const hint = useId();
  const [target, setTarget] = useState<{
    id: string; name: string; revision: number; count: number;
  } | null>(null);
  const [minutes, setMinutes] = useState("");
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const revision = hold.preview_revision;
  const eligible = hold.reason === "preview_paused" && typeof revision === "number" &&
    Number.isSafeInteger(revision) && revision > 0;
  const stale = !eligible || target?.id !== projectId || target.name !== projectName ||
    target.revision !== revision || target.count !== hold.ready_count;
  const valid = /^[1-9]\d?$/.test(minutes) && Number(minutes) <= 60;

  const resume = async () => {
    if (!target || stale || pending || !valid || error) return;
    setPending(true);
    try {
      const deadline = new Date(Date.now() + Number(minutes) * 60_000).toISOString();
      await api.resumeProjectQueue(target.id, target.revision, deadline);
      setTarget(null);
    } catch (reason) {
      setError(reason);
    } finally {
      // The response can be lost after the transition has already committed.
      // Always re-read the server state; never resend a mutation automatically.
      await client.invalidateQueries({ queryKey: queryKeys.readyWait(target.id) });
      setPending(false);
    }
  };
  return (
    <Dialog open={target !== null} onOpenChange={open => {
      if (pending) return;
      setError(null);
      setMinutes("");
      if (!open) setTarget(null);
      else if (eligible) setTarget({ id: projectId, name: projectName, revision, count: hold.ready_count });
    }}>
      {eligible && (
        <DialogTrigger asChild>
          <Button size="sm" variant="secondary" disabled={pending}>{t("readyWait.resume")}</Button>
        </DialogTrigger>
      )}
      {target && (
        <DialogContent className="max-h-[90vh] max-w-md overflow-y-auto [overflow-wrap:anywhere]">
          <DialogHeader>
            <DialogTitle>{t("readyWait.resumeTitle")}</DialogTitle>
            <DialogDescription>
              {t("readyWait.resumeTarget", { project: target.name, count: i18n.formatNumber(target.count) })}
            </DialogDescription>
          </DialogHeader>
          <p className="text-sm">{t("readyWait.resumeScope")}</p>
          <label className="grid gap-1 text-sm">
            {t("readyWait.duration")}
            <Input type="number" min={1} max={60} step={1} value={minutes} disabled={pending}
              onChange={event => setMinutes(event.target.value)} aria-describedby={hint}
              aria-invalid={Boolean(minutes) && !valid} />
          </label>
          <p id={hint} className="text-xs text-secondary">{t("readyWait.durationHint")}</p>
          {!pending && (error || stale) ? (
            <p role="alert" className="text-sm text-danger">
              {stale ? t("common.error.conflict") : localizedError(i18n, error)}
            </p>
          ) : null}
          <DialogFooter>
            <Button variant="secondary" disabled={pending} onClick={() => setTarget(null)}>
              {t("common.cancel")}
            </Button>
            <Button disabled={pending || stale || !valid || !!error} onClick={() => void resume()}>
              {t(pending ? "common.loading" : "readyWait.confirm")}
            </Button>
          </DialogFooter>
        </DialogContent>
      )}
    </Dialog>
  );
}

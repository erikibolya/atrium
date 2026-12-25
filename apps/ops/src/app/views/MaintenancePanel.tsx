import * as React from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Info,
  Loader2,
  ShieldCheck,
} from "lucide-react";
import {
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
  cn,
} from "@atrium/ui";
import {
  OPS_ACTION_NOTE_MAX_CHARS,
  OPS_ACTION_REASON_CODES,
  OPS_ACTION_REASON_LABEL_KEYS,
  noteCharCount,
  validateActionNote,
} from "../../features/actions/reason-codes";
import { generateIdempotencyKey } from "../../lib/api";
import type { OpsMessageKey } from "../../lib/catalog";
import { useOpsI18n } from "../../lib/i18n";
import type { OpsPermissions } from "../../lib/permissions";
import type { DeployDrainView, OpsActionCall } from "../../lib/types";
import { useOpsQuery } from "../../lib/use-query";
import { ParityError } from "../parity";
import {
  ErrorOrLoading,
  KeyValue,
  MetricTile,
  OpsPanel,
  StateBadge,
} from "../components";
import type { OpsViewProps } from "../view-types";

type Api = OpsViewProps["api"];
type AuthHandler = (error: unknown) => boolean;
type DrainActionKind = "start" | "wait" | "resume" | "abort";

const MAX_START_TIMEOUT_MS = 86_400_000;
const MAX_WAIT_TIMEOUT_MS = 300_000;

function drainStateInfo(drain: DeployDrainView): {
  tone: string;
  labelKey:
    | "maintenance.state.inactive"
    | "maintenance.state.draining"
    | "maintenance.state.drained"
    | "maintenance.state.timed_out";
} {
  if (!drain.active) {
    return { tone: "normal", labelKey: "maintenance.state.inactive" };
  }
  if (drain.timed_out) {
    return { tone: "warning", labelKey: "maintenance.state.timed_out" };
  }
  if (drain.drained) {
    return { tone: "success", labelKey: "maintenance.state.drained" };
  }
  return { tone: "draining", labelKey: "maintenance.state.draining" };
}

function parseTimeoutMs(
  raw: string,
  max: number,
): { value?: number; error?: "invalid" } {
  const trimmed = raw.trim();
  if (!trimmed) return {};
  if (!/^\d+$/.test(trimmed)) return { error: "invalid" };
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value <= 0 || value > max) {
    return { error: "invalid" };
  }
  return { value };
}

function drainStateLabel(
  t: ReturnType<typeof useOpsI18n>["t"],
  drain: DeployDrainView,
): string {
  return t(drainStateInfo(drain).labelKey);
}

function DrainActionDialog({
  kind,
  api,
  onClose,
  onUpdated,
  onAuthError,
}: {
  kind: DrainActionKind;
  api: Api;
  onClose: () => void;
  onUpdated: (view: DeployDrainView) => void;
  onAuthError: AuthHandler;
}) {
  const i18n = useOpsI18n();
  const { t, formatNumber } = i18n;
  const idempotencyKeyRef = React.useRef(generateIdempotencyKey());
  const [reasonCode, setReasonCode] = React.useState("deploy");
  const [note, setNote] = React.useState("");
  const [timeoutText, setTimeoutText] = React.useState(kind === "wait" ? "5000" : "");
  const [formError, setFormError] = React.useState<string | undefined>(undefined);
  const [submitError, setSubmitError] = React.useState<unknown>(undefined);
  const [busy, setBusy] = React.useState(false);
  const [receipt, setReceipt] = React.useState<{
    call: OpsActionCall<DeployDrainView>;
  } | null>(null);

  const titleKey: Record<DrainActionKind, OpsMessageKey> = {
    start: "maintenance.startTitle",
    wait: "maintenance.waitTitle",
    resume: "maintenance.resumeTitle",
    abort: "maintenance.abortTitle",
  };
  const confirmKey: Record<DrainActionKind, OpsMessageKey> = {
    start: "maintenance.confirmStart",
    wait: "maintenance.confirmWait",
    resume: "maintenance.confirmResume",
    abort: "maintenance.confirmAbort",
  };
  const consequenceKey: Record<DrainActionKind, OpsMessageKey> = {
    start: "maintenance.startConsequence",
    wait: "maintenance.waitConsequence",
    resume: "maintenance.resumeConsequence",
    abort: "maintenance.abortConsequence",
  };
  const receiptKey: Record<DrainActionKind, OpsMessageKey> = {
    start: "maintenance.receiptStarted",
    wait: "maintenance.receiptWaited",
    resume: "maintenance.receiptResumed",
    abort: "maintenance.receiptAborted",
  };
  const destructive = kind === "abort";
  const noteErrorCode = kind === "start" ? validateActionNote(note) : null;
  const noteError =
    noteErrorCode === "control_chars"
      ? t("actions.note.controlChars")
      : noteErrorCode === "too_long"
        ? t("actions.note.tooLong", { max: OPS_ACTION_NOTE_MAX_CHARS })
        : null;

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (busy || receipt) return;
    setFormError(undefined);
    setSubmitError(undefined);
    if (kind === "start") {
      if (noteErrorCode) return;
      const timeout = parseTimeoutMs(timeoutText, MAX_START_TIMEOUT_MS);
      if (timeout.error) {
        setFormError(t("maintenance.invalidTimeout"));
        return;
      }
      setBusy(true);
      try {
        const call = await api.startDeployDrain(
          {
            reason: note.trim() ? note.trim() : reasonCode,
            ...(timeout.value !== undefined ? { timeout_ms: timeout.value } : {}),
          },
          { idempotencyKey: idempotencyKeyRef.current },
        );
        setReceipt({ call });
        onUpdated(call.data);
      } catch (caught) {
        if (onAuthError(caught)) {
          onClose();
          return;
        }
        setSubmitError(caught);
      } finally {
        setBusy(false);
      }
      return;
    }
    if (kind === "wait") {
      const timeout = parseTimeoutMs(timeoutText, MAX_WAIT_TIMEOUT_MS);
      if (timeout.error) {
        setFormError(t("maintenance.invalidTimeout"));
        return;
      }
      setBusy(true);
      try {
        const call = await api.waitDeployDrain(
          timeout.value !== undefined ? { timeout_ms: timeout.value } : {},
          { idempotencyKey: idempotencyKeyRef.current },
        );
        setReceipt({ call });
        onUpdated(call.data);
      } catch (caught) {
        if (onAuthError(caught)) {
          onClose();
          return;
        }
        setSubmitError(caught);
      } finally {
        setBusy(false);
      }
      return;
    }
    setBusy(true);
    try {
      const call =
        kind === "resume"
          ? await api.resumeDeployDrain({ idempotencyKey: idempotencyKeyRef.current })
          : await api.abortDeployDrain({ idempotencyKey: idempotencyKeyRef.current });
      setReceipt({ call });
      onUpdated(call.data);
    } catch (caught) {
      if (onAuthError(caught)) {
        onClose();
        return;
      }
      setSubmitError(caught);
    } finally {
      setBusy(false);
    }
  };

  const receiptView = receipt?.call.data;
  const receiptState = receiptView ? drainStateInfo(receiptView) : null;

  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!next && !busy) onClose();
      }}
    >
      <DialogContent
        data-testid="maintenance-action-dialog"
        data-kind={kind}
        data-destructive={destructive ? "true" : "false"}
        data-tone={destructive ? "destructive" : "default"}
        showCloseButton={false}
        closeLabel={t("common.close")}
        className="max-w-lg"
      >
        <DialogHeader>
          <div className="flex items-start gap-2">
            {destructive ? (
              <AlertTriangle
                aria-hidden="true"
                className="mt-0.5 size-4 shrink-0 text-danger"
              />
            ) : (
              <Info aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-brand" />
            )}
            <div className="grid gap-1">
              <DialogTitle>{t(titleKey[kind])}</DialogTitle>
              <DialogDescription>{t("actions.dialogDescription")}</DialogDescription>
            </div>
          </div>
        </DialogHeader>

        {receipt && receiptView && receiptState ? (
          <>
            <div
              role="status"
              data-slot="maintenance-receipt"
              data-testid="maintenance-receipt"
              data-kind={kind}
              className={cn(
                "rounded-sm border px-2.5 py-2 text-xs",
                receiptView.timed_out
                  ? "border-warning-border bg-warning-bg"
                  : "border-success-border bg-success-bg",
              )}
            >
              <p className="mb-1 flex items-start gap-1.5 font-semibold text-primary">
                {receiptView.timed_out ? (
                  <AlertTriangle aria-hidden="true" className="mt-0.5 size-3.5 shrink-0 text-warning" />
                ) : (
                  <CheckCircle2 aria-hidden="true" className="mt-0.5 size-3.5 shrink-0 text-success" />
                )}
                <span>{t(receiptKey[kind])}</span>
              </p>
              {receipt.call.idempotentReplay ? (
                <p className="mb-1 text-[11px] text-secondary">
                  {t("actions.receipt.replayed")}
                </p>
              ) : null}
              <ul className="m-0 list-disc space-y-0.5 break-words pl-4 text-primary">
                <li>
                  {t("maintenance.receiptState", {
                    state: drainStateLabel(t, receiptView),
                  })}
                </li>
                <li>
                  {t("maintenance.receiptRevision", {
                    revision: formatNumber(receiptView.revision),
                  })}
                </li>
                <li>
                  {t("maintenance.receiptLeases", {
                    leases: formatNumber(receiptView.active_leases),
                    projects: formatNumber(receiptView.active_projects),
                    workers: formatNumber(receiptView.active_workers),
                  })}
                </li>
              </ul>
              {receiptView.timed_out ? (
                <p className="mb-0 mt-1 font-medium text-warning">
                  {t("maintenance.receiptTimedOut")}
                </p>
              ) : null}
            </div>
            <DialogFooter>
              <Button type="button" variant="secondary" size="sm" onClick={onClose}>
                {t("common.close")}
              </Button>
            </DialogFooter>
          </>
        ) : (
          <form onSubmit={(event) => void submit(event)} noValidate className="grid gap-2.5">
            <div
              data-slot="maintenance-consequences"
              className={cn(
                "rounded-sm border px-2.5 py-2 text-xs",
                destructive
                  ? "border-danger-border bg-danger-bg"
                  : "border-default bg-panel",
              )}
            >
              <p className="mb-1 font-semibold text-secondary">
                {t("actions.consequences")}
              </p>
              <p className="m-0 text-primary">{t(consequenceKey[kind])}</p>
            </div>

            {kind === "start" ? (
              <>
                <label className="grid gap-1 text-[11px] text-secondary">
                  <span>{t("maintenance.reasonType")}</span>
                  <Select
                    aria-label={t("maintenance.reasonType")}
                    value={reasonCode}
                    disabled={busy}
                    onChange={(event) => setReasonCode(event.target.value)}
                  >
                    {OPS_ACTION_REASON_CODES.map((code) => (
                      <option key={code} value={code}>
                        {t(OPS_ACTION_REASON_LABEL_KEYS[code])}
                      </option>
                    ))}
                  </Select>
                </label>
                <label className="grid gap-1 text-[11px] text-secondary">
                  <span>{t("maintenance.noteLabel")}</span>
                  <Textarea
                    aria-label={t("maintenance.noteLabel")}
                    placeholder={t("maintenance.notePlaceholder")}
                    value={note}
                    maxLength={OPS_ACTION_NOTE_MAX_CHARS}
                    disabled={busy}
                    aria-invalid={noteError ? "true" : undefined}
                    onChange={(event) => setNote(event.target.value)}
                  />
                  <span className="flex items-center justify-between gap-2 text-[11px] text-muted">
                    <span>{t("maintenance.reasonHelp")}</span>
                    <span className="font-mono">
                      {t("actions.note.counter", {
                        count: noteCharCount(note),
                        max: OPS_ACTION_NOTE_MAX_CHARS,
                      })}
                    </span>
                  </span>
                  {noteError ? (
                    <span role="alert" className="text-[11px] text-danger">
                      {noteError}
                    </span>
                  ) : null}
                </label>
                <label className="grid gap-1 text-[11px] text-secondary">
                  <span>{t("maintenance.timeoutLabel")}</span>
                  <Input
                    aria-label={t("maintenance.timeoutLabel")}
                    inputMode="numeric"
                    placeholder={t("maintenance.timeoutPlaceholder")}
                    value={timeoutText}
                    disabled={busy}
                    onChange={(event) => setTimeoutText(event.target.value)}
                  />
                </label>
              </>
            ) : null}

            {kind === "wait" ? (
              <label className="grid gap-1 text-[11px] text-secondary">
                <span>{t("maintenance.waitTimeoutLabel")}</span>
                <Input
                  aria-label={t("maintenance.waitTimeoutLabel")}
                  inputMode="numeric"
                  placeholder={t("maintenance.waitTimeoutPlaceholder")}
                  value={timeoutText}
                  disabled={busy}
                  onChange={(event) => setTimeoutText(event.target.value)}
                />
              </label>
            ) : null}

            {formError ? (
              <div
                role="alert"
                className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
              >
                {formError}
              </div>
            ) : null}
            <ParityError error={submitError} />

            <DialogFooter>
              <Button
                type="button"
                variant="secondary"
                size="sm"
                disabled={busy}
                onClick={onClose}
              >
                {t("actions.cancel")}
              </Button>
              <Button
                type="submit"
                variant={destructive ? "danger" : "primary"}
                size="sm"
                disabled={busy}
                aria-busy={busy ? "true" : "false"}
              >
                {busy ? (
                  <Loader2 aria-hidden="true" className="size-3 animate-spin" />
                ) : null}
                {busy
                  ? kind === "wait"
                    ? t("maintenance.waiting")
                    : t("maintenance.working")
                  : t(confirmKey[kind])}
              </Button>
            </DialogFooter>
          </form>
        )}
      </DialogContent>
    </Dialog>
  );
}

export function MaintenancePanel({
  api,
  permissions,
  refreshKey,
  onAuthError,
}: {
  api: Api;
  permissions: OpsPermissions;
  refreshKey: number;
  onAuthError: AuthHandler;
}) {
  const i18n = useOpsI18n();
  const { t, formatDateTime, formatNumber } = i18n;
  const query = useOpsQuery(
    (signal) => api.getDeployDrain(signal),
    [api, refreshKey],
    onAuthError,
  );
  const [override, setOverride] = React.useState<DeployDrainView | undefined>(undefined);
  const [dialogKind, setDialogKind] = React.useState<DrainActionKind | null>(null);
  React.useEffect(() => {
    setOverride(undefined);
  }, [refreshKey]);

  const drain = override ?? query.data;
  const canMutate = permissions.canMutate;
  const lockReason = !canMutate
    ? permissions.readOnly
      ? t("actions.gate.readOnly")
      : t("actions.gate.scope")
    : undefined;
  const stateInfo = drain ? drainStateInfo(drain) : null;

  return (
    <>
      <OpsPanel
        data-testid="maintenance-drain"
        title={t("maintenance.title")}
        icon={<ShieldCheck aria-hidden="true" />}
        bodyClassName="p-2"
      >
        <ErrorOrLoading
          loading={query.loading && !drain}
          error={drain ? undefined : query.error}
          onRetry={query.reload}
          loadingLabel={t("maintenance.loading")}
        >
          {drain && stateInfo ? (
            <div className="grid gap-2">
              <div className="flex flex-wrap items-center gap-2">
                <StateBadge state={stateInfo.tone} label={t(stateInfo.labelKey)} />
                <span className="text-[11px] text-muted">
                  {t("maintenance.revision")}: {formatNumber(drain.revision)}
                </span>
                {drain.reason ? (
                  <span
                    data-slot="maintenance-reason"
                    className="min-w-0 break-words text-[11px] text-secondary"
                  >
                    {t("maintenance.reason")}: {drain.reason}
                  </span>
                ) : null}
                {lockReason ? (
                  <span
                    data-slot="maintenance-locked"
                    data-locked-reason={permissions.readOnly ? "read_only" : "missing_scope"}
                    title={lockReason}
                    className="text-[11px] text-muted"
                  >
                    {lockReason}
                  </span>
                ) : null}
              </div>

              <div className="grid grid-cols-3 gap-1.5">
                <MetricTile
                  label={t("maintenance.activeLeases")}
                  value={formatNumber(drain.active_leases)}
                  tone={drain.active_leases > 0 ? "warning" : "default"}
                />
                <MetricTile
                  label={t("maintenance.activeProjects")}
                  value={formatNumber(drain.active_projects)}
                />
                <MetricTile
                  label={t("maintenance.activeWorkers")}
                  value={formatNumber(drain.active_workers)}
                />
              </div>

              <dl className="m-0 grid grid-cols-1 gap-x-4 sm:grid-cols-2">
                {drain.timeout_ms !== undefined ? (
                  <KeyValue label={t("maintenance.timeout")} mono>
                    {t("maintenance.timeoutValue", {
                      ms: formatNumber(drain.timeout_ms),
                    })}
                  </KeyValue>
                ) : null}
                {drain.started_at ? (
                  <KeyValue label={t("maintenance.startedAt")}>
                    {formatDateTime(drain.started_at)}
                  </KeyValue>
                ) : null}
                {drain.drained_at ? (
                  <KeyValue label={t("maintenance.drainedAt")}>
                    {formatDateTime(drain.drained_at)}
                  </KeyValue>
                ) : null}
                {drain.timed_out_at ? (
                  <KeyValue label={t("maintenance.timedOutAt")}>
                    {formatDateTime(drain.timed_out_at)}
                  </KeyValue>
                ) : null}
                {drain.resumed_at ? (
                  <KeyValue label={t("maintenance.resumedAt")}>
                    {formatDateTime(drain.resumed_at)}
                  </KeyValue>
                ) : null}
              </dl>

              <div className="flex flex-wrap items-center gap-1.5">
                <Button
                  type="button"
                  variant="primary"
                  size="xs"
                  data-testid="maintenance-start"
                  disabled={!canMutate}
                  title={lockReason}
                  onClick={() => setDialogKind("start")}
                >
                  {t("maintenance.start")}
                </Button>
                <Button
                  type="button"
                  variant="secondary"
                  size="xs"
                  data-testid="maintenance-wait"
                  disabled={!canMutate}
                  title={lockReason}
                  onClick={() => setDialogKind("wait")}
                >
                  {t("maintenance.wait")}
                </Button>
                <Button
                  type="button"
                  variant="secondary"
                  size="xs"
                  data-testid="maintenance-resume"
                  disabled={!canMutate}
                  title={lockReason}
                  onClick={() => setDialogKind("resume")}
                >
                  {t("maintenance.resume")}
                </Button>
                <Button
                  type="button"
                  variant="danger"
                  size="xs"
                  data-testid="maintenance-abort"
                  disabled={!canMutate}
                  title={lockReason}
                  onClick={() => setDialogKind("abort")}
                >
                  {t("maintenance.abort")}
                </Button>
              </div>
            </div>
          ) : null}
        </ErrorOrLoading>
      </OpsPanel>
      {dialogKind ? (
        <DrainActionDialog
          key={dialogKind}
          kind={dialogKind}
          api={api}
          onClose={() => setDialogKind(null)}
          onUpdated={(view) => setOverride(view)}
          onAuthError={onAuthError}
        />
      ) : null}
    </>
  );
}

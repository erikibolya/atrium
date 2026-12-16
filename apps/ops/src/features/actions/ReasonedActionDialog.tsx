import * as React from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Info,
  Loader2,
  XCircle,
} from "lucide-react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Select,
  Textarea,
  cn,
} from "@atrium/ui";
import { useOpsI18n } from "../../lib/i18n";
import type { OpsActionReasonCode } from "../../lib/types";
import { formatActionError } from "./errors";
import {
  OPS_ACTION_NOTE_MAX_CHARS,
  OPS_ACTION_REASON_CODES,
  OPS_ACTION_REASON_LABEL_KEYS,
  noteCharCount,
  validateActionNote,
  type ReasonedActionBody,
} from "./reason-codes";

export interface ReasonedActionReceipt {
  replayed: boolean;
  title: string;
  lines?: readonly string[];
  warning?: string;
  tone?: "success" | "warning" | "danger";
}

export interface ReasonedActionDialogProps {
  open: boolean;
  title: string;
  description?: string;
  targetLabel?: string;
  consequence?: string;
  consequences?: readonly string[];
  confirmLabel: string;
  destructive?: boolean;
  defaultReason?: OpsActionReasonCode;
  /** Optional fixed reason; when set the reason select is replaced by a read-only value. */
  fixedReason?: OpsActionReasonCode;
  busy?: boolean;
  error?: unknown;
  receipt?: ReasonedActionReceipt | null;
  /** Changes whenever a new action session opens; resets reason/note/validation state. */
  formKey?: string | number;
  onCancel: () => void;
  onCloseReceipt?: () => void;
  onSubmit: (body: ReasonedActionBody) => void;
}

/**
 * Shared typed-reason confirmation dialog for every Ops admin action (P7-03).
 * Uses the `@atrium/ui` Radix Dialog primitives (focus trap, Escape, focus return), semantic
 * tokens only, a server-enum reason select, a bounded/validated note, destructive confirm
 * styling, and success/replay receipts.
 */
export function ReasonedActionDialog({
  open,
  title,
  description,
  targetLabel,
  consequence,
  consequences,
  confirmLabel,
  destructive = false,
  defaultReason,
  fixedReason,
  busy = false,
  error,
  receipt = null,
  formKey,
  onCancel,
  onCloseReceipt,
  onSubmit,
}: ReasonedActionDialogProps) {
  const i18n = useOpsI18n();
  const { t } = i18n;
  const [reason, setReason] = React.useState<string>(fixedReason ?? defaultReason ?? "");
  const [note, setNote] = React.useState("");
  const [reasonTouched, setReasonTouched] = React.useState(false);
  const descId = React.useId();
  const consequenceId = React.useId();
  const reasonErrorId = React.useId();
  const noteErrorId = React.useId();
  const noteHintId = React.useId();

  React.useEffect(() => {
    if (!open) return;
    setReason(fixedReason ?? defaultReason ?? "");
    setNote("");
    setReasonTouched(false);
  }, [open, formKey, fixedReason, defaultReason]);

  const effectiveReason = (fixedReason ?? reason) as OpsActionReasonCode | "";
  const reasonError = reasonTouched && !effectiveReason ? t("actions.reason.required") : null;
  const noteErrorCode = validateActionNote(note);
  const noteError =
    noteErrorCode === "control_chars"
      ? t("actions.note.controlChars")
      : noteErrorCode === "too_long"
        ? t("actions.note.tooLong", { max: OPS_ACTION_NOTE_MAX_CHARS })
        : null;
  const noteCount = noteCharCount(note);
  const errorView =
    error !== null && error !== undefined && error !== ""
      ? formatActionError(i18n, error)
      : null;
  const hasConsequences = Boolean(consequence) || (consequences?.length ?? 0) > 0;

  const handleOpenChange = (next: boolean) => {
    if (!next && !busy) onCancel();
  };

  const handleSubmit = (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (busy || receipt) return;
    setReasonTouched(true);
    if (!effectiveReason) return;
    if (noteErrorCode) return;
    const trimmed = note.trim();
    onSubmit({
      reason_code: effectiveReason,
      ...(trimmed ? { note: trimmed } : {}),
    });
  };

  const receiptTone = receipt?.tone ?? "success";
  const receiptClasses =
    receiptTone === "danger"
      ? "border-danger-border bg-danger-bg"
      : receiptTone === "warning"
        ? "border-warning-border bg-warning-bg"
        : "border-success-border bg-success-bg";
  const receiptIcon =
    receiptTone === "danger" ? (
      <XCircle aria-hidden="true" className="size-3.5 shrink-0 text-danger" />
    ) : receiptTone === "warning" ? (
      <AlertTriangle aria-hidden="true" className="size-3.5 shrink-0 text-warning" />
    ) : receipt?.replayed ? (
      <Info aria-hidden="true" className="size-3.5 shrink-0 text-info" />
    ) : (
      <CheckCircle2 aria-hidden="true" className="size-3.5 shrink-0 text-success" />
    );

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogContent
        data-testid="reasoned-action-dialog"
        data-slot="reasoned-action-dialog"
        data-destructive={destructive ? "true" : "false"}
        data-tone={destructive ? "destructive" : "default"}
        aria-busy={busy ? "true" : "false"}
        aria-describedby={`${descId} ${consequenceId}`}
        showCloseButton={!busy && !receipt}
        closeLabel={t("common.close")}
        className="max-w-lg"
        onOpenAutoFocus={(event) => {
          const root = event.currentTarget as HTMLElement | null;
          if (destructive) {
            const cancel = root?.querySelector<HTMLButtonElement>("[data-action-cancel]");
            if (cancel) {
              event.preventDefault();
              cancel.focus();
            }
          } else {
            const firstField = root?.querySelector<HTMLElement>(
              "[data-action-reason], [data-action-note]",
            );
            if (firstField) {
              event.preventDefault();
              firstField.focus();
            }
          }
        }}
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
              <DialogTitle>{title}</DialogTitle>
              <DialogDescription id={descId}>
                {description ?? t("actions.dialogDescription")}
              </DialogDescription>
            </div>
          </div>
        </DialogHeader>

        {targetLabel ? (
          <div
            data-slot="action-target"
            className="rounded-sm border border-subtle bg-panel-raised px-2.5 py-1.5 text-xs text-primary"
          >
            <span className="text-muted">{t("actions.target")}: </span>
            <span className="break-words font-medium">{targetLabel}</span>
          </div>
        ) : null}

        {hasConsequences ? (
          <div
            id={consequenceId}
            data-slot="action-consequences"
            className={cn(
              "rounded-sm border px-2.5 py-2 text-xs",
              destructive
                ? "border-danger-border bg-danger-bg"
                : "border-default bg-panel",
            )}
          >
            <p className="mb-1 font-semibold text-secondary">{t("actions.consequences")}</p>
            {consequence ? <p className="m-0 text-primary">{consequence}</p> : null}
            {consequences && consequences.length > 0 ? (
              <ul className="m-0 list-disc space-y-1 pl-4 text-primary">
                {consequences.map((item) => (
                  <li key={item}>{item}</li>
                ))}
              </ul>
            ) : null}
          </div>
        ) : (
          <div id={consequenceId} className="sr-only" />
        )}

        {receipt ? (
          <div
            role="status"
            data-slot="action-receipt"
            data-replay={receipt.replayed ? "true" : "false"}
            data-tone={receiptTone}
            className={cn("rounded-sm border px-2.5 py-2 text-xs", receiptClasses)}
          >
            <p className="mb-1 flex items-start gap-1.5 font-semibold text-primary">
              {receiptIcon}
              <span>{receipt.title}</span>
            </p>
            {receipt.replayed ? (
              <p className="mb-1 text-[11px] text-secondary" data-slot="action-receipt-replay">
                {t("actions.receipt.replayed")}
              </p>
            ) : null}
            {receipt.lines && receipt.lines.length > 0 ? (
              <ul className="m-0 list-disc space-y-0.5 break-words pl-4 text-primary">
                {receipt.lines.map((line, index) => (
                  <li key={`${index}-${line}`}>{line}</li>
                ))}
              </ul>
            ) : null}
            {receipt.warning ? (
              <p
                data-slot="action-receipt-warning"
                className="mb-0 mt-1.5 font-medium text-danger"
              >
                {receipt.warning}
              </p>
            ) : null}
          </div>
        ) : errorView ? (
          <div
            role="alert"
            data-slot="action-error"
            className="rounded-sm border border-danger-border bg-danger-bg px-2.5 py-2 text-xs text-danger"
          >
            <div className="flex items-start gap-1.5">
              <AlertTriangle aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
              <span className="min-w-0 flex-1 break-words">{errorView.message}</span>
            </div>
            {errorView.requestId ? (
              <p className="mb-0 mt-1 font-mono text-[10px] text-secondary">
                {t("actions.error.requestId", { id: errorView.requestId })}
              </p>
            ) : null}
          </div>
        ) : null}

        {receipt ? (
          <DialogFooter>
            <Button
              type="button"
              variant="secondary"
              size="sm"
              data-action-close=""
              onClick={onCloseReceipt ?? onCancel}
            >
              {t("common.close")}
            </Button>
          </DialogFooter>
        ) : (
          <form onSubmit={handleSubmit} noValidate className="grid gap-2.5">
            {!fixedReason ? (
              <label className="grid gap-1 text-[11px] text-secondary">
                <span>{t("actions.reason.label")}</span>
                <Select
                  data-action-reason=""
                  aria-label={t("actions.reason.label")}
                  aria-required="true"
                  aria-invalid={reasonError ? "true" : undefined}
                  aria-describedby={reasonError ? reasonErrorId : undefined}
                  value={reason}
                  disabled={busy}
                  onChange={(event) => {
                    setReason(event.target.value);
                    if (event.target.value) setReasonTouched(false);
                  }}
                >
                  <option value="">{t("actions.reason.placeholder")}</option>
                  {OPS_ACTION_REASON_CODES.map((code) => (
                    <option key={code} value={code}>
                      {t(OPS_ACTION_REASON_LABEL_KEYS[code])}
                    </option>
                  ))}
                </Select>
                {reasonError ? (
                  <span id={reasonErrorId} role="alert" className="text-[11px] text-danger">
                    {reasonError}
                  </span>
                ) : null}
              </label>
            ) : (
              <div
                data-slot="action-fixed-reason"
                className="rounded-sm border border-subtle bg-panel-raised px-2.5 py-1.5 text-xs text-primary"
              >
                <span className="text-muted">{t("actions.reason.label")}: </span>
                <span className="font-medium">
                  {t(OPS_ACTION_REASON_LABEL_KEYS[fixedReason])}
                </span>
              </div>
            )}

            <label className="grid gap-1 text-[11px] text-secondary">
              <span>{t("actions.note.label")}</span>
              <Textarea
                data-action-note=""
                aria-label={t("actions.note.label")}
                aria-invalid={noteError ? "true" : undefined}
                aria-describedby={noteError ? `${noteErrorId} ${noteHintId}` : noteHintId}
                placeholder={t("actions.note.placeholder")}
                value={note}
                maxLength={OPS_ACTION_NOTE_MAX_CHARS}
                disabled={busy}
                onChange={(event) => setNote(event.target.value)}
              />
              <span
                id={noteHintId}
                data-slot="action-note-counter"
                className={cn(
                  "block text-right font-mono text-[10px]",
                  noteCount > OPS_ACTION_NOTE_MAX_CHARS ? "text-danger" : "text-muted",
                )}
              >
                {t("actions.note.counter", {
                  count: noteCount,
                  max: OPS_ACTION_NOTE_MAX_CHARS,
                })}
              </span>
              {noteError ? (
                <span id={noteErrorId} role="alert" className="text-[11px] text-danger">
                  {noteError}
                </span>
              ) : null}
            </label>

            <DialogFooter>
              <Button
                type="button"
                variant="secondary"
                size="sm"
                data-action-cancel=""
                disabled={busy}
                onClick={onCancel}
              >
                {t("actions.cancel")}
              </Button>
              <Button
                type="submit"
                variant={destructive ? "danger" : "primary"}
                size="sm"
                data-action-confirm=""
                data-destructive={destructive ? "true" : "false"}
                disabled={busy}
                aria-busy={busy ? "true" : "false"}
              >
                {busy ? (
                  <Loader2 aria-hidden="true" className="size-3 animate-spin" />
                ) : null}
                {confirmLabel}
                {busy ? <span className="sr-only">{t("actions.working")}</span> : null}
              </Button>
            </DialogFooter>
          </form>
        )}
      </DialogContent>
    </Dialog>
  );
}

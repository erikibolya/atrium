import * as React from "react";
import { AlertTriangle, Check, Copy, KeyRound } from "lucide-react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@atrium/ui";
import { formatActionError } from "../features/actions/errors";
import { useOpsI18n } from "../lib/i18n";

/** Splits comma/whitespace separated form entries into unique trimmed values. */
export function splitList(value: string): string[] {
  const seen = new Set<string>();
  const result: string[] = [];
  for (const part of value.split(/[\s,]+/)) {
    const trimmed = part.trim();
    if (!trimmed || seen.has(trimmed)) continue;
    seen.add(trimmed);
    result.push(trimmed);
  }
  return result;
}

/**
 * Normalizes a form timestamp to the canonical UTC RFC 3339 millisecond form required by the
 * wire contracts. Returns `undefined` when blank and `null` when the input cannot be parsed.
 */
export function normalizeWireTimestamp(raw: string): string | undefined | null {
  const trimmed = raw.trim();
  if (!trimmed) return undefined;
  const parsed = new Date(trimmed);
  if (Number.isNaN(parsed.getTime())) return null;
  return parsed.toISOString();
}

/** Parses an optional non-negative integer form value. */
export function parseOptionalNonNegativeInt(raw: string): number | undefined | null {
  const trimmed = raw.trim();
  if (!trimmed) return undefined;
  if (!/^\d+$/.test(trimmed)) return null;
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value < 0) return null;
  return value;
}

/** Normalizes a SHA-256 input to `sha256:<lowercase hex>` when possible, otherwise trims it. */
export function normalizeSha256(raw: string): string {
  const trimmed = raw.trim();
  if (/^[0-9a-fA-F]{64}$/.test(trimmed)) {
    return `sha256:${trimmed.toLowerCase()}`;
  }
  if (trimmed.toLowerCase().startsWith("sha256:")) {
    return `sha256:${trimmed.slice("sha256:".length).toLowerCase()}`;
  }
  return trimmed;
}

/**
 * Detects obvious private-key/password/secret material so the update form can fail closed
 * without echoing or sending secrets. Public signatures and public key ids are allowed.
 */
export function containsSecretMaterial(text: string): boolean {
  return (
    /-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----/.test(text) ||
    /"private_key"\s*:/i.test(text) ||
    /"privateKey"\s*:/i.test(text) ||
    /"secret"\s*:/i.test(text) ||
    /"password"\s*:/i.test(text) ||
    /"signing_secret"\s*:/i.test(text) ||
    /\bBearer\s+atr_(?:pat|agt)_/i.test(text) ||
    /\batr_(?:pat|agt)_[A-Za-z0-9_-]{8,}/.test(text)
  );
}

export function ParityError({ error }: { error: unknown }) {
  const i18n = useOpsI18n();
  const { t } = i18n;
  if (error === undefined || error === null || error === "") return null;
  const view = formatActionError(i18n, error);
  return (
    <div
      role="alert"
      data-slot="parity-error"
      className="rounded-sm border border-danger-border bg-danger-bg px-2.5 py-2 text-xs text-danger"
    >
      <div className="flex items-start gap-1.5">
        <AlertTriangle aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
        <div className="min-w-0 flex-1 break-words">
          <span>{view.message}</span>
          {view.requestId ? (
            <p className="mb-0 mt-1 font-mono text-[10px] text-secondary">
              {t("actions.error.requestId", { id: view.requestId })}
            </p>
          ) : null}
        </div>
      </div>
    </div>
  );
}

export function CopyButton({
  value,
  label,
  testId,
}: {
  value: string;
  label: string;
  testId?: string;
}) {
  const { t } = useOpsI18n();
  const [state, setState] = React.useState<"idle" | "copied" | "failed">("idle");
  const handleCopy = async () => {
    try {
      const clipboard = globalThis.navigator?.clipboard;
      if (!clipboard || typeof clipboard.writeText !== "function") {
        throw new Error("clipboard_unavailable");
      }
      await clipboard.writeText(value);
      setState("copied");
    } catch {
      setState("failed");
    }
  };
  return (
    <span className="inline-flex flex-wrap items-center gap-1.5">
      <Button
        type="button"
        variant="secondary"
        size="xs"
        data-testid={testId}
        onClick={() => void handleCopy()}
      >
        {state === "copied" ? (
          <Check aria-hidden="true" className="size-3" />
        ) : (
          <Copy aria-hidden="true" className="size-3" />
        )}
        {label}
      </Button>
      {state === "copied" ? (
        <span role="status" data-slot="copy-status" className="text-[11px] text-success">
          {t("common.copied")}
        </span>
      ) : state === "failed" ? (
        <span role="alert" data-slot="copy-error" className="text-[11px] text-danger">
          {t("access.copyFailed")}
        </span>
      ) : null}
    </span>
  );
}

export interface OneTimeSecretField {
  label: string;
  value: string;
  testId?: string;
  copyLabel: string;
  copyTestId?: string;
}

/**
 * Displays one-time tokens/links held only in React form state. The parent must unmount this
 * dialog (or clear the secret state) on close; nothing here touches localStorage or logs.
 */
export function OneTimeSecretDialog({
  title,
  description,
  fields,
  warning,
  onClose,
}: {
  title: string;
  description?: string;
  fields: OneTimeSecretField[];
  warning?: string;
  onClose: () => void;
}) {
  const { t } = useOpsI18n();
  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!next) onClose();
      }}
    >
      <DialogContent
        data-testid="one-time-secret-dialog"
        data-slot="one-time-secret-dialog"
        className="max-w-xl"
        showCloseButton={false}
        closeLabel={t("common.close")}
      >
        <DialogHeader>
          <div className="flex items-start gap-2">
            <KeyRound aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-brand" />
            <div className="grid gap-1">
              <DialogTitle>{title}</DialogTitle>
              {description ? <DialogDescription>{description}</DialogDescription> : null}
            </div>
          </div>
        </DialogHeader>
        <div
          role="note"
          data-slot="one-time-warning"
          className="rounded-sm border border-warning-border bg-warning-bg px-2.5 py-2 text-xs text-warning"
        >
          {warning ?? t("access.shownOnce")}
        </div>
        <div className="grid gap-2">
          {fields.map((field) => (
            <div
              key={field.label}
              data-slot="one-time-field"
              className="grid gap-1 rounded-sm border border-subtle bg-panel-raised p-2"
            >
              <div className="text-[11px] font-medium text-secondary">{field.label}</div>
              <code
                data-testid={field.testId}
                className="block break-all rounded-sm border border-subtle bg-canvas px-2 py-1 font-mono text-[11px] text-primary"
              >
                {field.value}
              </code>
              <div>
                <CopyButton
                  value={field.value}
                  label={field.copyLabel}
                  {...(field.copyTestId ? { testId: field.copyTestId } : {})}
                />
              </div>
            </div>
          ))}
        </div>
        <DialogFooter>
          <Button type="button" variant="secondary" size="sm" onClick={onClose}>
            {t("common.close")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

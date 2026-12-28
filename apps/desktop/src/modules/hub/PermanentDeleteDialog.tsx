import * as React from "react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
} from "@atrium/ui";

export interface PermanentDeleteDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description: string;
  consequences: readonly string[];
  consequencesTitle?: string;
  nameLabel: string;
  nameHint: string;
  mismatchLabel: string;
  expectedName: string;
  confirmLabel: string;
  workingLabel: string;
  cancelLabel: string;
  loading: boolean;
  confirmDisabled?: boolean;
  error?: React.ReactNode;
  extra?: React.ReactNode;
  onConfirm: (confirmation: string) => void;
}

/**
 * Typed-name confirmation for permanent delete endpoints. The confirm button stays disabled
 * until the trimmed input exactly matches the target project name or task title.
 */
export function PermanentDeleteDialog({
  open,
  onOpenChange,
  title,
  description,
  consequences,
  consequencesTitle,
  nameLabel,
  nameHint,
  mismatchLabel,
  expectedName,
  confirmLabel,
  workingLabel,
  cancelLabel,
  loading,
  confirmDisabled,
  error,
  extra,
  onConfirm,
}: PermanentDeleteDialogProps) {
  const [confirmation, setConfirmation] = React.useState("");
  const inputId = React.useId();
  const hintId = `${inputId}-hint`;
  const errorId = `${inputId}-error`;

  React.useEffect(() => {
    if (open) setConfirmation("");
  }, [open]);

  const matches = confirmation.trim() === expectedName;
  const showMismatch = confirmation.length > 0 && !matches;
  const describedBy = showMismatch ? `${hintId} ${errorId}` : hintId;

  return (
    <Dialog open={open} onOpenChange={(next) => (!loading ? onOpenChange(next) : undefined)}>
      <DialogContent
        showCloseButton={false}
        className="max-w-md"
        data-testid="permanent-delete-dialog"
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        {consequences.length > 0 ? (
          <div
            data-slot="confirm-consequences"
            className="rounded-sm border border-default bg-panel px-2.5 py-2 text-xs"
          >
            {consequencesTitle ? (
              <p className="mb-1 font-semibold text-secondary">{consequencesTitle}</p>
            ) : null}
            <ul className="list-disc space-y-1 pl-4 text-secondary">
              {consequences.map((item) => (
                <li key={item}>{item}</li>
              ))}
            </ul>
          </div>
        ) : null}
        {extra}
        <div className="grid gap-1 text-xs text-secondary">
          <label htmlFor={inputId} className="font-medium text-secondary">
            {nameLabel}
          </label>
          <Input
            id={inputId}
            value={confirmation}
            onChange={(event) => setConfirmation(event.target.value)}
            aria-describedby={describedBy}
            aria-invalid={showMismatch ? "true" : undefined}
            disabled={loading}
            autoComplete="off"
            data-testid="permanent-delete-confirmation-input"
          />
          <p id={hintId} className="text-xs text-muted">
            {nameHint}
          </p>
          {showMismatch ? (
            <p id={errorId} role="alert" className="text-xs text-danger">
              {mismatchLabel}
            </p>
          ) : null}
        </div>
        {error}
        <DialogFooter>
          <Button
            variant="secondary"
            onClick={() => onOpenChange(false)}
            disabled={loading}
            data-testid="permanent-delete-cancel"
          >
            {cancelLabel}
          </Button>
          <Button
            variant="danger"
            onClick={() => onConfirm(confirmation)}
            disabled={loading || confirmDisabled || !matches}
            data-testid="permanent-delete-confirm"
          >
            {loading ? workingLabel : confirmLabel}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

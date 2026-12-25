import * as React from "react";
import { Dialog as DialogPrimitive } from "radix-ui";
import { AlertTriangle, X } from "lucide-react";
import { cn } from "../lib/cn";
import { Button } from "./button";

export const Dialog = DialogPrimitive.Root;
export const DialogTrigger = DialogPrimitive.Trigger;
export const DialogClose = DialogPrimitive.Close;
export const DialogPortal = DialogPrimitive.Portal;

/**
 * Tracks whether an overlay is rendered inside a modal dialog so nested portals
 * can use the modal layer instead of the base dropdown layer.
 */
const DialogContentLayerContext = React.createContext(false);

export function useDialogContentLayer(): boolean {
  return React.useContext(DialogContentLayerContext);
}

export const DialogOverlay = React.forwardRef<
  React.ComponentRef<typeof DialogPrimitive.Overlay>,
  React.ComponentPropsWithoutRef<typeof DialogPrimitive.Overlay>
>(function DialogOverlay({ className, ...props }, ref) {
  return (
    <DialogPrimitive.Overlay
      ref={ref}
      data-slot="dialog-overlay"
      className={cn(
        "fixed inset-0 z-[var(--atrium-z-modal)] bg-scrim data-[state=closed]:animate-out data-[state=open]:animate-in data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0",
        className,
      )}
      {...props}
    />
  );
});

export interface DialogContentProps
  extends React.ComponentPropsWithoutRef<typeof DialogPrimitive.Content> {
  showCloseButton?: boolean;
  closeLabel?: string;
}

export const DialogContent = React.forwardRef<
  React.ComponentRef<typeof DialogPrimitive.Content>,
  DialogContentProps
>(function DialogContent(
  { className, children, showCloseButton = true, closeLabel = "Close", ...props },
  ref,
) {
  return (
    <DialogPortal>
      <DialogOverlay />
      <DialogPrimitive.Content
        ref={ref}
        data-slot="dialog-content"
        className={cn(
          "fixed left-1/2 top-1/2 z-[var(--atrium-z-modal)] grid w-[calc(100%-2rem)] max-w-lg -translate-x-1/2 -translate-y-1/2 gap-3 rounded-md border border-default bg-overlay p-4 text-primary shadow-[var(--atrium-shadow-modal)] focus:outline-none data-[state=closed]:animate-out data-[state=open]:animate-in data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 data-[state=closed]:zoom-out-95 data-[state=open]:zoom-in-95",
          className,
        )}
        {...props}
      >
        <DialogContentLayerContext.Provider value={true}>
          {children}
          {showCloseButton ? (
            <DialogPrimitive.Close asChild>
              <button
                type="button"
                aria-label={closeLabel}
                className="absolute right-2 top-2 inline-flex h-6 w-6 items-center justify-center rounded-sm text-secondary transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
              >
                <X className="size-3.5" aria-hidden="true" />
              </button>
            </DialogPrimitive.Close>
          ) : null}
        </DialogContentLayerContext.Provider>
      </DialogPrimitive.Content>
    </DialogPortal>
  );
});

export function DialogHeader({
  className,
  ...props
}: React.HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      data-slot="dialog-header"
      className={cn("flex flex-col gap-1 pr-6 text-left", className)}
      {...props}
    />
  );
}

export function DialogFooter({
  className,
  ...props
}: React.HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      data-slot="dialog-footer"
      className={cn("flex flex-row justify-end gap-2 pt-1", className)}
      {...props}
    />
  );
}

export const DialogTitle = React.forwardRef<
  React.ComponentRef<typeof DialogPrimitive.Title>,
  React.ComponentPropsWithoutRef<typeof DialogPrimitive.Title>
>(function DialogTitle({ className, ...props }, ref) {
  return (
    <DialogPrimitive.Title
      ref={ref}
      className={cn("text-sm font-semibold leading-tight text-primary", className)}
      {...props}
    />
  );
});

export const DialogDescription = React.forwardRef<
  React.ComponentRef<typeof DialogPrimitive.Description>,
  React.ComponentPropsWithoutRef<typeof DialogPrimitive.Description>
>(function DialogDescription({ className, ...props }, ref) {
  return (
    <DialogPrimitive.Description
      ref={ref}
      className={cn("text-xs leading-relaxed text-secondary", className)}
      {...props}
    />
  );
});

export interface ConfirmDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: React.ReactNode;
  /** Typed consequences shown to the user before confirming. */
  consequences?: readonly string[];
  consequencesTitle?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  tone?: "default" | "destructive";
  onConfirm: () => void;
  onCancel?: () => void;
  loading?: boolean;
  confirmDisabled?: boolean;
}

/**
 * Shared confirmation dialog with explicit, typed consequences. Destructive
 * actions use danger styling and must always be confirmed here.
 */
export function ConfirmDialog({
  open,
  onOpenChange,
  title,
  description,
  consequences,
  consequencesTitle = "Consequences",
  confirmLabel = "Confirm",
  cancelLabel = "Cancel",
  tone = "default",
  onConfirm,
  onCancel,
  loading = false,
  confirmDisabled = false,
}: ConfirmDialogProps) {
  const destructive = tone === "destructive";
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        data-tone={tone}
        showCloseButton={false}
        className="max-w-md"
        onOpenAutoFocus={(event) => {
          // Keep initial focus on the safe cancel action for destructive prompts.
          const target = event.currentTarget as HTMLElement | null;
          const cancel = target?.querySelector<HTMLButtonElement>("[data-confirm-cancel]");
          if (destructive && cancel) {
            event.preventDefault();
            cancel.focus();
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
            ) : null}
            <div className="grid gap-1">
              <DialogTitle>{title}</DialogTitle>
              {description ? <DialogDescription>{description}</DialogDescription> : null}
            </div>
          </div>
        </DialogHeader>
        {consequences && consequences.length > 0 ? (
          <div
            data-slot="confirm-consequences"
            className="rounded-sm border border-default bg-panel px-2.5 py-2 text-xs"
          >
            <p className="mb-1 font-semibold text-secondary">{consequencesTitle}</p>
            <ul className="list-disc space-y-1 pl-4 text-secondary">
              {consequences.map((item) => (
                <li key={item}>{item}</li>
              ))}
            </ul>
          </div>
        ) : null}
        <DialogFooter>
          <Button
            variant="secondary"
            data-confirm-cancel=""
            disabled={loading}
            onClick={() => {
              onCancel?.();
              onOpenChange(false);
            }}
          >
            {cancelLabel}
          </Button>
          <Button
            variant={destructive ? "danger" : "primary"}
            data-confirm-accept=""
            disabled={confirmDisabled || loading}
            onClick={onConfirm}
          >
            {confirmLabel}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

import * as React from "react";
import { AlertTriangle, CheckCircle2, Info, X, XCircle } from "lucide-react";
import { cn } from "../lib/cn";
import { Button } from "./button";

export type ToastVariant = "default" | "success" | "warning" | "danger" | "info";

export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface ToastInput {
  title: string;
  description?: string;
  variant?: ToastVariant;
  /** Auto-dismiss delay in ms; 0 keeps the toast until dismissed. Default 5000. */
  duration?: number;
  action?: ToastAction;
}

export interface ToastRecord extends ToastInput {
  id: string;
  variant: ToastVariant;
  duration: number;
}

export interface ToastContextValue {
  toasts: readonly ToastRecord[];
  toast: (input: ToastInput) => string;
  dismiss: (id: string) => void;
  dismissAll: () => void;
}

const ToastContext = React.createContext<ToastContextValue | null>(null);

const variantIcon: Record<ToastVariant, React.ComponentType<{ className?: string }>> = {
  default: Info,
  success: CheckCircle2,
  warning: AlertTriangle,
  danger: XCircle,
  info: Info,
};

const variantIconColor: Record<ToastVariant, string> = {
  default: "text-brand",
  success: "text-success",
  warning: "text-warning",
  danger: "text-danger",
  info: "text-info",
};

const variantEdgeColor: Record<ToastVariant, string> = {
  default: "border-l-brand",
  success: "border-l-success",
  warning: "border-l-warning",
  danger: "border-l-danger",
  info: "border-l-info",
};

export function ToastProvider({ children }: { children: React.ReactNode }) {
  const [toasts, setToasts] = React.useState<ToastRecord[]>([]);
  const counterRef = React.useRef(0);
  const timersRef = React.useRef(new Map<string, ReturnType<typeof setTimeout>>());

  const clearTimer = React.useCallback((id: string) => {
    const timer = timersRef.current.get(id);
    if (timer !== undefined) {
      clearTimeout(timer);
      timersRef.current.delete(id);
    }
  }, []);

  const dismiss = React.useCallback(
    (id: string) => {
      clearTimer(id);
      setToasts((current) => current.filter((item) => item.id !== id));
    },
    [clearTimer],
  );

  const dismissAll = React.useCallback(() => {
    for (const timer of timersRef.current.values()) clearTimeout(timer);
    timersRef.current.clear();
    setToasts([]);
  }, []);

  const toast = React.useCallback(
    (input: ToastInput): string => {
      counterRef.current += 1;
      const id = `atrium-toast-${counterRef.current}`;
      const duration = input.duration ?? 5000;
      const record: ToastRecord = {
        ...input,
        id,
        variant: input.variant ?? "default",
        duration,
      };
      setToasts((current) => [...current.slice(-4), record]);
      if (duration > 0) {
        const timer = setTimeout(() => {
          timersRef.current.delete(id);
          setToasts((current) => current.filter((item) => item.id !== id));
        }, duration);
        timersRef.current.set(id, timer);
      }
      return id;
    },
    [],
  );

  React.useEffect(() => {
    const timers = timersRef.current;
    return () => {
      for (const timer of timers.values()) clearTimeout(timer);
      timers.clear();
    };
  }, []);

  const value = React.useMemo<ToastContextValue>(
    () => ({ toasts, toast, dismiss, dismissAll }),
    [toasts, toast, dismiss, dismissAll],
  );

  return (
    <ToastContext.Provider value={value}>
      {children}
      <div
        data-slot="toast-viewport"
        aria-label="Notifications"
        className="pointer-events-none fixed bottom-8 right-3 z-[var(--atrium-z-toast)] flex w-80 max-w-[calc(100vw-1.5rem)] flex-col gap-2"
      >
        {toasts.map((item) => {
          const Icon = variantIcon[item.variant];
          return (
            <div
              key={item.id}
              role={item.variant === "danger" ? "alert" : "status"}
              aria-live={item.variant === "danger" ? "assertive" : "polite"}
              data-slot="toast"
              data-variant={item.variant}
              className={cn(
                "pointer-events-auto flex items-start gap-2 rounded-md border border-default border-l-2 bg-panel-raised p-2.5 text-primary shadow-[var(--atrium-shadow-modal)] animate-in fade-in-0 slide-in-from-bottom-2",
                variantEdgeColor[item.variant],
              )}
            >
              <Icon className={cn("mt-0.5 size-4 shrink-0", variantIconColor[item.variant])} />
              <div className="min-w-0 flex-1">
                <p className="text-xs font-semibold leading-tight text-primary">{item.title}</p>
                {item.description ? (
                  <p className="mt-0.5 text-xs leading-relaxed text-secondary">
                    {item.description}
                  </p>
                ) : null}
                {item.action ? (
                  <Button
                    variant="secondary"
                    size="xs"
                    className="mt-1.5"
                    onClick={() => {
                      item.action?.onClick();
                      dismiss(item.id);
                    }}
                  >
                    {item.action.label}
                  </Button>
                ) : null}
              </div>
              <button
                type="button"
                aria-label={`Dismiss notification: ${item.title}`}
                onClick={() => dismiss(item.id)}
                className="inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-sm text-muted transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
              >
                <X className="size-3" aria-hidden="true" />
              </button>
            </div>
          );
        })}
      </div>
    </ToastContext.Provider>
  );
}

export function useToast(): ToastContextValue {
  const context = React.useContext(ToastContext);
  if (!context) {
    throw new Error("useToast must be used within a ToastProvider from @atrium/ui.");
  }
  return context;
}

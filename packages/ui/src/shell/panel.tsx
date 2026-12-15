import * as React from "react";
import { cn } from "../lib/cn";

export interface PanelProps extends React.HTMLAttributes<HTMLDivElement> {
  /** Use the raised surface token (`bg-panel-raised`). */
  raised?: boolean;
  /** Add a subtle border around the panel. */
  bordered?: boolean;
}

export const Panel = React.forwardRef<HTMLDivElement, PanelProps>(function Panel(
  { className, raised = false, bordered = false, ...props },
  ref,
) {
  return (
    <div
      ref={ref}
      data-slot="panel"
      className={cn(
        "flex min-h-0 min-w-0 flex-col bg-panel text-primary",
        raised && "bg-panel-raised",
        bordered && "rounded-md border border-subtle",
        className,
      )}
      {...props}
    />
  );
});

export interface PanelHeaderProps extends Omit<React.HTMLAttributes<HTMLDivElement>, "title"> {
  title?: React.ReactNode;
  icon?: React.ReactNode;
  description?: React.ReactNode;
  actions?: React.ReactNode;
}

export const PanelHeader = React.forwardRef<HTMLDivElement, PanelHeaderProps>(
  function PanelHeader({ className, title, icon, description, actions, children, ...props }, ref) {
    return (
      <div
        ref={ref}
        data-slot="panel-header"
        className={cn(
          "flex h-7 shrink-0 items-center justify-between gap-2 border-b border-subtle bg-panel-raised px-2",
          className,
        )}
        {...props}
      >
        <div className="flex min-w-0 items-center gap-1.5">
          {icon ? (
            <span className="inline-flex shrink-0 items-center text-muted [&_svg]:size-3.5">
              {icon}
            </span>
          ) : null}
          {title !== undefined ? (
            <span className="truncate text-xs font-semibold uppercase tracking-wide text-secondary">
              {title}
            </span>
          ) : null}
          {description ? (
            <span className="truncate text-xs text-muted">{description}</span>
          ) : null}
          {children}
        </div>
        {actions ? <div className="flex shrink-0 items-center gap-1">{actions}</div> : null}
      </div>
    );
  },
);

export function PanelBody({
  className,
  ...props
}: React.HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      data-slot="panel-body"
      className={cn("min-h-0 min-w-0 flex-1 overflow-auto p-2", className)}
      {...props}
    />
  );
}

export function PanelFooter({
  className,
  ...props
}: React.HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      data-slot="panel-footer"
      className={cn(
        "flex shrink-0 items-center justify-between gap-2 border-t border-subtle bg-panel-raised px-2 py-1 text-xs text-secondary",
        className,
      )}
      {...props}
    />
  );
}

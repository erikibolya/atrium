import * as React from "react";
import { cn } from "../lib/cn";
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "../components/tooltip";

export interface AppShellProps extends React.HTMLAttributes<HTMLDivElement> {
  titleBar?: React.ReactNode;
  activityRail?: React.ReactNode;
  inspector?: React.ReactNode;
  statusBar?: React.ReactNode;
  children: React.ReactNode;
}

/**
 * Top-level Adobe-like productivity shell: title bar, optional left activity
 * rail, central content region, optional collapsible inspector and status bar.
 */
export function AppShell({
  className,
  titleBar,
  activityRail,
  inspector,
  statusBar,
  children,
  ...props
}: AppShellProps) {
  return (
    <div
      data-slot="app-shell"
      className={cn(
        "flex h-screen w-screen flex-col overflow-hidden bg-window text-primary",
        className,
      )}
      {...props}
    >
      {titleBar}
      <div data-slot="app-body" className="flex min-h-0 min-w-0 flex-1 overflow-hidden">
        {activityRail}
        <main
          data-slot="app-main"
          className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-window"
        >
          {children}
        </main>
        {inspector}
      </div>
      {statusBar}
    </div>
  );
}

export interface TitleBarProps extends Omit<React.HTMLAttributes<HTMLElement>, "title"> {
  title?: React.ReactNode;
  subtitle?: React.ReactNode;
  icon?: React.ReactNode;
  left?: React.ReactNode;
  center?: React.ReactNode;
  right?: React.ReactNode;
  /** Mark the bar as a Tauri window drag region. */
  dragRegion?: boolean;
}

export function TitleBar({
  className,
  title,
  subtitle,
  icon,
  left,
  center,
  right,
  dragRegion = false,
  children,
  ...props
}: TitleBarProps) {
  return (
    <header
      data-slot="titlebar"
      data-tauri-drag-region={dragRegion ? "" : undefined}
      className={cn(
        "flex h-8 shrink-0 select-none items-center gap-2 border-b border-subtle bg-toolbar px-2 text-xs text-secondary",
        className,
      )}
      {...props}
    >
      <div data-slot="titlebar-left" className="flex min-w-0 shrink-0 items-center gap-2">
        {icon ? <span className="inline-flex shrink-0 items-center">{icon}</span> : null}
        {title !== undefined ? (
          <span className="truncate text-sm font-semibold tracking-tight text-primary">
            {title}
          </span>
        ) : null}
        {subtitle !== undefined ? (
          <span className="hidden truncate text-xs text-muted md:inline">{subtitle}</span>
        ) : null}
        {left}
      </div>
      <div
        data-slot="titlebar-center"
        className="flex min-w-0 flex-1 items-center justify-center gap-2 px-2"
      >
        {center}
      </div>
      <div
        data-slot="titlebar-right"
        className="flex min-w-0 shrink-0 items-center justify-end gap-1"
      >
        {right}
        {children}
      </div>
    </header>
  );
}

export interface ActivityRailItem {
  id: string;
  label: string;
  icon: React.ReactNode;
  shortcut?: string;
  badge?: React.ReactNode;
  disabled?: boolean;
}

export interface ActivityRailProps extends Omit<React.HTMLAttributes<HTMLElement>, "onSelect"> {
  items: readonly ActivityRailItem[];
  activeId: string;
  onSelect: (id: string) => void;
  ariaLabel?: string;
  footer?: React.ReactNode;
}

export function ActivityRail({
  className,
  items,
  activeId,
  onSelect,
  ariaLabel = "Workspace modules",
  footer,
  ...props
}: ActivityRailProps) {
  return (
    <TooltipProvider delayDuration={250}>
      <nav
        aria-label={ariaLabel}
        data-slot="activity-rail"
        className={cn(
          "flex w-11 shrink-0 flex-col items-center justify-between border-r border-subtle bg-toolbar py-1.5",
          className,
        )}
        {...props}
      >
        <div className="flex flex-col items-center gap-1">
          {items.map((item) => {
            const active = item.id === activeId;
            return (
              <Tooltip key={item.id}>
                <TooltipTrigger asChild>
                  <button
                    type="button"
                    aria-label={item.label}
                    aria-current={active ? "page" : undefined}
                    disabled={item.disabled}
                    data-slot="activity-rail-item"
                    data-active={active ? "true" : "false"}
                    onClick={() => onSelect(item.id)}
                    className={cn(
                      "relative inline-flex h-8 w-8 items-center justify-center rounded-sm text-secondary transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring disabled:pointer-events-none disabled:opacity-40 [&_svg]:size-4",
                      active && "bg-selected text-primary",
                    )}
                  >
                    {active ? (
                      <span
                        aria-hidden="true"
                        data-slot="activity-rail-indicator"
                        className="absolute left-0 top-1.5 h-5 w-0.5 rounded-full bg-brand"
                      />
                    ) : null}
                    {item.icon}
                    {item.badge !== undefined ? (
                      <span className="absolute right-0.5 top-0.5 inline-flex min-w-3 items-center justify-center rounded-full bg-brand px-1 text-[9px] font-semibold leading-3 text-on-brand">
                        {item.badge}
                      </span>
                    ) : null}
                  </button>
                </TooltipTrigger>
                <TooltipContent side="right" className="flex items-center gap-1.5">
                  <span>{item.label}</span>
                  {item.shortcut ? (
                    <kbd className="rounded-sm border border-default bg-panel px-1 font-mono text-[10px] text-muted">
                      {item.shortcut}
                    </kbd>
                  ) : null}
                </TooltipContent>
              </Tooltip>
            );
          })}
        </div>
        {footer ? <div className="flex flex-col items-center gap-1">{footer}</div> : null}
      </nav>
    </TooltipProvider>
  );
}

export interface InspectorProps extends Omit<React.HTMLAttributes<HTMLElement>, "title"> {
  title?: React.ReactNode;
  icon?: React.ReactNode;
  actions?: React.ReactNode;
  footer?: React.ReactNode;
}

export function Inspector({
  className,
  title,
  icon,
  actions,
  footer,
  children,
  ...props
}: InspectorProps) {
  return (
    <aside
      data-slot="inspector"
      className={cn(
        "flex w-72 shrink-0 flex-col border-l border-subtle bg-panel text-primary",
        className,
      )}
      {...props}
    >
      {title !== undefined || actions !== undefined ? (
        <div
          data-slot="inspector-header"
          className="flex h-7 shrink-0 items-center justify-between gap-2 border-b border-subtle bg-panel-raised px-2"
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
          </div>
          {actions ? <div className="flex shrink-0 items-center gap-1">{actions}</div> : null}
        </div>
      ) : null}
      <div data-slot="inspector-body" className="min-h-0 flex-1 overflow-auto">
        {children}
      </div>
      {footer ? (
        <div
          data-slot="inspector-footer"
          className="shrink-0 border-t border-subtle bg-panel-raised px-2 py-1.5"
        >
          {footer}
        </div>
      ) : null}
    </aside>
  );
}

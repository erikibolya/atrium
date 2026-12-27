import * as React from "react";
import { ChevronLeft, ChevronRight, ExternalLink } from "lucide-react";
import { cn } from "../lib/cn";
import { Badge, type BadgeVariant } from "../components/badge";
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

export type ActivityRailBadgeTone =
  | "brand"
  | "attention"
  | "info"
  | "danger"
  | "success"
  | "neutral";

/** Structured, accessible activity badge rendered on a rail item (semantic token tones only). */
export interface ActivityRailBadge {
  /** Localized status summary shown in the badge accessible name and tooltip. */
  label: string;
  /** Visible count; when omitted or `dot` is true a compact status dot is rendered. */
  count?: number;
  tone?: ActivityRailBadgeTone;
  /** Render a status dot instead of the numeric count. */
  dot?: boolean;
  /** Machine-readable status mirrored to data attributes for styling/tests. */
  status?: string;
}

const ACTIVITY_BADGE_VARIANT: Record<ActivityRailBadgeTone, BadgeVariant> = {
  brand: "brand",
  attention: "warning",
  info: "info",
  danger: "danger",
  success: "success",
  neutral: "neutral",
};

const ACTIVITY_BADGE_DOT: Record<ActivityRailBadgeTone, string> = {
  brand: "bg-brand",
  attention: "bg-warning",
  info: "bg-info",
  danger: "bg-danger",
  success: "bg-success",
  neutral: "bg-muted",
};

export interface ActivityRailItem {
  id: string;
  label: string;
  icon: React.ReactNode;
  shortcut?: string;
  badge?: React.ReactNode;
  /** Structured activity badge with localized accessible label, count/dot and semantic tone. */
  activityBadge?: ActivityRailBadge;
  disabled?: boolean;
  /** Accessible label for the opt-in detach action; enables the control when onDetach is set. */
  detachLabel?: string;
}

export const ACTIVITY_RAIL_STORAGE_KEY = "atrium.activity-rail.expanded";

function readExpandedPreference(storageKey: string): boolean | undefined {
  if (typeof window === "undefined") return undefined;
  try {
    const stored = window.localStorage.getItem(storageKey);
    if (stored === "true" || stored === "false") return stored === "true";
  } catch {
    // The host can still supply an appropriate layout for this window.
  }
  return undefined;
}

function writeExpandedPreference(storageKey: string, expanded: boolean): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(storageKey, expanded ? "true" : "false");
  } catch {
    // Storage can be unavailable in restricted WebViews; keep the in-memory state.
  }
}

export interface ActivityRailProps extends Omit<React.HTMLAttributes<HTMLElement>, "onSelect"> {
  items: readonly ActivityRailItem[];
  activeId: string;
  onSelect: (id: string) => void;
  ariaLabel?: string;
  footer?: React.ReactNode;
  /** Controlled expanded state. Omit to use persisted uncontrolled state. */
  expanded?: boolean;
  /** Responsive default until the user chooses a layout. Defaults to collapsed. */
  defaultExpanded?: boolean;
  onExpandedChange?: (expanded: boolean) => void;
  storageKey?: string;
  expandLabel?: string;
  collapseLabel?: string;
  /** Explicit opt-in detach handler; never called by normal rail selection. */
  onDetach?: (id: string) => void;
}

export function ActivityRail({
  className,
  items,
  activeId,
  onSelect,
  ariaLabel = "Workspace modules",
  footer,
  expanded,
  defaultExpanded,
  onExpandedChange,
  storageKey = ACTIVITY_RAIL_STORAGE_KEY,
  expandLabel = "Expand activity rail",
  collapseLabel = "Collapse activity rail",
  onDetach,
  ...props
}: ActivityRailProps) {
  const controlled = expanded !== undefined;
  const [preference, setPreference] = React.useState(() => readExpandedPreference(storageKey));
  const isExpanded = expanded ?? preference ?? defaultExpanded ?? false;
  const generatedId = React.useId().replace(/[^a-zA-Z0-9_-]/g, "");
  const itemsId = `activity-rail-items-${generatedId}`;

  const toggleExpanded = () => {
    const next = !isExpanded;
    if (!controlled) setPreference(next);
    writeExpandedPreference(storageKey, next);
    onExpandedChange?.(next);
  };

  const activitySummaries = items
    .filter((item) => item.activityBadge !== undefined)
    .map((item) => `${item.label}: ${item.activityBadge!.label}`);

  return (
    <TooltipProvider delayDuration={250}>
      <nav
        aria-label={ariaLabel}
        data-slot="activity-rail"
        data-expanded={isExpanded ? "true" : "false"}
        className={cn(
          "flex shrink-0 flex-col justify-between border-r border-subtle bg-toolbar py-1.5",
          isExpanded ? "w-44 items-stretch px-1.5" : "w-11 items-center",
          className,
        )}
        {...props}
      >
        <div
          id={itemsId}
          data-slot="activity-rail-items"
          className={cn("flex flex-col gap-1", isExpanded ? "w-full items-stretch" : "items-center")}
        >
          {items.map((item) => {
            const active = item.id === activeId;
            const showDetach = isExpanded && item.detachLabel !== undefined && onDetach !== undefined;
            return (
              <div
                key={item.id}
                data-slot="activity-rail-row"
                className={cn("flex items-center", isExpanded ? "w-full gap-1" : "")}
              >
                <Tooltip>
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
                        "relative inline-flex h-8 items-center rounded-sm text-secondary transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring disabled:pointer-events-none disabled:opacity-40 [&_svg]:size-4",
                        isExpanded
                          ? "h-9 min-w-0 flex-1 justify-start gap-2 px-2"
                          : "w-8 justify-center",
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
                      {isExpanded ? (
                        <span
                          data-slot="activity-rail-label"
                          className="min-w-0 flex-1 truncate text-left text-sm font-medium"
                        >
                          {item.label}
                        </span>
                      ) : null}
                      {item.activityBadge !== undefined ? (
                        (() => {
                          const badge = item.activityBadge;
                          const tone = badge.tone ?? "brand";
                          const showDot = badge.dot === true || badge.count === undefined;
                          const badgeLabel = `${item.label}: ${badge.label}`;
                          return (
                            <Badge
                              variant={ACTIVITY_BADGE_VARIANT[tone]}
                              role="status"
                              aria-live="polite"
                              aria-label={badgeLabel}
                              data-slot="activity-rail-badge"
                              data-activity-badge={item.id}
                              data-activity-tone={tone}
                              data-activity-status={badge.status}
                              data-activity-count={badge.count ?? 0}
                              className={cn(
                                "gap-0 rounded-full px-1 py-0 text-[9px] font-semibold leading-3",
                                showDot
                                  ? "size-2 min-w-0 border-0 bg-transparent p-0"
                                  : "min-w-3 border",
                                isExpanded ? "ml-auto shrink-0" : "absolute right-0.5 top-0.5",
                              )}
                            >
                              {showDot ? (
                                <span
                                  aria-hidden="true"
                                  data-slot="activity-rail-badge-dot"
                                  className={cn(
                                    "block size-1.5 rounded-full",
                                    ACTIVITY_BADGE_DOT[tone],
                                  )}
                                />
                              ) : (
                                <span aria-hidden="true">{badge.count}</span>
                              )}
                            </Badge>
                          );
                        })()
                      ) : item.badge !== undefined ? (
                        <span
                          className={cn(
                            "inline-flex min-w-3 items-center justify-center rounded-full bg-brand px-1 text-[9px] font-semibold leading-3 text-on-brand",
                            isExpanded ? "ml-auto shrink-0" : "absolute right-0.5 top-0.5",
                          )}
                        >
                          {item.badge}
                        </span>
                      ) : null}
                    </button>
                  </TooltipTrigger>
                  <TooltipContent side="right">
                    <div className="flex flex-col gap-0.5">
                      <div className="flex items-center gap-1.5">
                        <span>{item.label}</span>
                        {item.shortcut ? (
                          <kbd className="rounded-sm border border-default bg-panel px-1 font-mono text-[10px] text-muted">
                            {item.shortcut}
                          </kbd>
                        ) : null}
                      </div>
                      {item.activityBadge !== undefined ? (
                        <span
                          data-slot="activity-rail-tooltip-status"
                          className="text-[11px] text-secondary"
                        >
                          {item.activityBadge.label}
                        </span>
                      ) : null}
                    </div>
                  </TooltipContent>
                </Tooltip>
                {showDetach ? (
                  <Tooltip>
                    <TooltipTrigger asChild>
                      <button
                        type="button"
                        aria-label={item.detachLabel}
                        title={item.detachLabel}
                        disabled={item.disabled}
                        data-slot="activity-rail-detach"
                        onClick={() => onDetach?.(item.id)}
                        className="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-sm text-muted transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring disabled:pointer-events-none disabled:opacity-40 [&_svg]:size-3.5"
                      >
                        <ExternalLink aria-hidden="true" />
                      </button>
                    </TooltipTrigger>
                    <TooltipContent side="right">{item.detachLabel}</TooltipContent>
                  </Tooltip>
                ) : null}
              </div>
            );
          })}
          <div
            data-slot="activity-rail-live"
            className="sr-only"
            aria-live="polite"
            aria-atomic="true"
          >
            {activitySummaries.join(". ")}
          </div>
        </div>
        <div
          className={cn(
            "flex flex-col gap-1",
            isExpanded ? "w-full items-stretch" : "items-center",
          )}
        >
          {footer ? (
            <div
              className={cn(
                "flex flex-col gap-1",
                isExpanded ? "items-stretch" : "items-center",
              )}
            >
              {footer}
            </div>
          ) : null}
          <Tooltip>
            <TooltipTrigger asChild>
              <button
                type="button"
                data-slot="activity-rail-toggle"
                aria-label={isExpanded ? collapseLabel : expandLabel}
                aria-expanded={isExpanded}
                aria-controls={itemsId}
                onClick={toggleExpanded}
                className={cn(
                  "inline-flex h-7 items-center rounded-sm text-muted transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                  isExpanded ? "w-full justify-start gap-2 px-2" : "w-8 justify-center",
                )}
              >
                {isExpanded ? (
                  <ChevronLeft className="size-3.5 shrink-0" aria-hidden="true" />
                ) : (
                  <ChevronRight className="size-3.5 shrink-0" aria-hidden="true" />
                )}
                {isExpanded ? (
                  <span className="truncate text-xs">{collapseLabel}</span>
                ) : null}
              </button>
            </TooltipTrigger>
            <TooltipContent side="right">
              {isExpanded ? collapseLabel : expandLabel}
            </TooltipContent>
          </Tooltip>
        </div>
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

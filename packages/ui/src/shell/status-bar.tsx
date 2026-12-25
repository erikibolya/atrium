import * as React from "react";
import { cn } from "../lib/cn";

export type StatusTone = "neutral" | "brand" | "success" | "warning" | "danger" | "info";

const toneText: Record<StatusTone, string> = {
  neutral: "text-secondary",
  brand: "text-brand",
  success: "text-success",
  warning: "text-warning",
  danger: "text-danger",
  info: "text-info",
};

const toneDot: Record<StatusTone, string> = {
  neutral: "bg-muted",
  brand: "bg-brand",
  success: "bg-success",
  warning: "bg-warning",
  danger: "bg-danger",
  info: "bg-info",
};

export interface StatusBarProps extends React.HTMLAttributes<HTMLElement> {
  label?: string;
  left?: React.ReactNode;
  center?: React.ReactNode;
  right?: React.ReactNode;
}

export function StatusBar({
  className,
  label = "Status bar",
  left,
  center,
  right,
  children,
  ...props
}: StatusBarProps) {
  return (
    <footer
      role="contentinfo"
      aria-label={label}
      data-slot="status-bar"
      className={cn(
        "flex h-6 shrink-0 items-center justify-between gap-3 border-t border-subtle bg-toolbar px-2 text-xs text-secondary",
        className,
      )}
      {...props}
    >
      <div data-slot="status-bar-left" className="flex min-w-0 items-center gap-3">
        {left}
      </div>
      {center ? (
        <div
          data-slot="status-bar-center"
          className="hidden min-w-0 flex-1 items-center justify-center gap-2 sm:flex"
        >
          {center}
        </div>
      ) : null}
      <div data-slot="status-bar-right" className="flex min-w-0 items-center gap-3">
        {right}
        {children}
      </div>
    </footer>
  );
}

export interface StatusBarItemProps extends React.HTMLAttributes<HTMLSpanElement> {
  tone?: StatusTone;
  dot?: boolean;
  icon?: React.ReactNode;
}

export function StatusBarItem({
  className,
  tone = "neutral",
  dot = false,
  icon,
  children,
  ...props
}: StatusBarItemProps) {
  return (
    <span
      data-slot="status-bar-item"
      data-tone={tone}
      className={cn(
        "inline-flex min-w-0 items-center gap-1.5 whitespace-nowrap text-xs",
        toneText[tone],
        className,
      )}
      {...props}
    >
      {dot ? (
        <span
          aria-hidden="true"
          data-slot="status-dot"
          className={cn("size-1.5 shrink-0 rounded-full", toneDot[tone])}
        />
      ) : null}
      {icon ? (
        <span className="inline-flex shrink-0 items-center [&_svg]:size-3">{icon}</span>
      ) : null}
      <span className="truncate">{children}</span>
    </span>
  );
}

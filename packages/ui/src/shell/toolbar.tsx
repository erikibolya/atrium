import * as React from "react";
import { cn } from "../lib/cn";

export interface ToolbarProps extends React.HTMLAttributes<HTMLDivElement> {
  label: string;
  orientation?: "horizontal" | "vertical";
}

export const Toolbar = React.forwardRef<HTMLDivElement, ToolbarProps>(function Toolbar(
  { className, label, orientation = "horizontal", ...props },
  ref,
) {
  return (
    <div
      ref={ref}
      role="toolbar"
      aria-label={label}
      aria-orientation={orientation}
      data-slot="toolbar"
      className={cn(
        "flex shrink-0 items-center gap-1 border-b border-subtle bg-toolbar px-1.5 py-1",
        orientation === "vertical" && "flex-col border-b-0 border-r",
        className,
      )}
      {...props}
    />
  );
});

export function ToolbarGroup({
  className,
  ...props
}: React.HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      data-slot="toolbar-group"
      className={cn("flex items-center gap-0.5", className)}
      {...props}
    />
  );
}

export function ToolbarSeparator({
  className,
  ...props
}: React.HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      data-slot="toolbar-separator"
      className={cn("mx-1 h-4 w-px shrink-0 bg-subtle", className)}
      {...props}
    />
  );
}

export function ToolbarSpacer({ className, ...props }: React.HTMLAttributes<HTMLDivElement>) {
  return <div data-slot="toolbar-spacer" className={cn("min-w-0 flex-1", className)} {...props} />;
}

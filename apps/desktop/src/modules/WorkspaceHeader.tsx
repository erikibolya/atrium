import type { ComponentPropsWithoutRef, ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import { cn } from "@atrium/ui";

type Props = ComponentPropsWithoutRef<"header"> & {
  workspace: "hub" | "design" | "brief" | "capture";
  icon?: LucideIcon;
  heading?: string;
  description?: string;
  actions?: ReactNode;
};

/** Project selection and live status belong to the shell. This row holds local navigation and actions. */
export function WorkspaceHeader({
  workspace, icon: Icon, heading, description, children, actions, className, ...props
}: Props) {
  return (
    <header
      role="presentation"
      {...props}
      data-workspace-header={workspace}
      className={cn(
        "flex min-h-12 min-w-0 shrink-0 items-center gap-2 border-b border-subtle bg-toolbar px-3 py-1.5",
        className,
      )}
    >
      {Icon && (
        <span
          data-slot={`${workspace === "design" ? "studio" : workspace}-brand-mark`}
          className="inline-flex size-7 shrink-0 items-center justify-center rounded-md bg-brand text-on-brand"
        >
          <Icon className="size-4" aria-hidden="true" />
        </span>
      )}
      {heading && <h1 className="truncate text-base font-semibold text-primary">{heading}</h1>}
      {description && <span className="hidden min-w-0 truncate text-sm text-secondary lg:inline">{description}</span>}
      {children}
      {actions && (
        <div className="ml-auto flex shrink-0 items-center gap-1.5" data-workspace-actions={workspace}>
          {actions}
        </div>
      )}
    </header>
  );
}

export function WorkspaceEmpty({
  icon: Icon, title, description, children, ...props
}: ComponentPropsWithoutRef<"div"> & { icon: LucideIcon; title: string; description?: string }) {
  return (
    <div {...props} className="flex flex-col items-center gap-2 rounded-lg border border-subtle bg-panel px-4 py-8 text-center">
      <Icon aria-hidden="true" className="mb-1 size-6 text-brand" />
      <p className="text-sm font-semibold text-primary">{title}</p>
      {description && <p className="max-w-md text-sm leading-relaxed text-secondary">{description}</p>}
      {children}
    </div>
  );
}

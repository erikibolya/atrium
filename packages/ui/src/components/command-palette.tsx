import * as React from "react";
import { Command } from "cmdk";
import { Search } from "lucide-react";
import { Dialog as DialogPrimitive } from "radix-ui";
import { cn } from "../lib/cn";
import { DialogOverlay } from "./dialog";

const CommandPaletteCloseContext = React.createContext<(() => void) | undefined>(undefined);

export interface CommandPaletteProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Accessible label for the command input/list. */
  label?: string;
  className?: string;
  children: React.ReactNode;
}

/**
 * Accessible Ctrl/Cmd+K command palette shell combining Radix Dialog (focus
 * trap, Esc handling) with cmdk filtering/keyboard navigation.
 */
export function CommandPalette({
  open,
  onOpenChange,
  label = "Command palette",
  className,
  children,
}: CommandPaletteProps) {
  const close = React.useCallback(() => onOpenChange(false), [onOpenChange]);
  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal>
        <DialogOverlay />
        <DialogPrimitive.Content
          data-slot="command-palette"
          aria-label={label}
          className={cn(
            "fixed left-1/2 top-[14%] z-[var(--atrium-z-modal)] w-[min(620px,calc(100vw-2rem))] -translate-x-1/2 overflow-hidden rounded-md border border-default bg-overlay text-primary shadow-[var(--atrium-shadow-modal)] focus:outline-none data-[state=closed]:animate-out data-[state=open]:animate-in data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 data-[state=closed]:zoom-out-95 data-[state=open]:zoom-in-95",
            className,
          )}
        >
          <DialogPrimitive.Title className="sr-only">{label}</DialogPrimitive.Title>
          <DialogPrimitive.Description className="sr-only">
            Search and run Atrium commands with the keyboard.
          </DialogPrimitive.Description>
          <Command label={label} className="flex flex-col bg-overlay text-primary">
            <CommandPaletteCloseContext.Provider value={close}>
              {children}
            </CommandPaletteCloseContext.Provider>
          </Command>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

export interface CommandPaletteInputProps
  extends React.ComponentPropsWithoutRef<typeof Command.Input> {
  wrapperClassName?: string;
}

export const CommandPaletteInput = React.forwardRef<
  React.ComponentRef<typeof Command.Input>,
  CommandPaletteInputProps
>(function CommandPaletteInput({ className, wrapperClassName, ...props }, ref) {
  return (
    <div
      className={cn(
        "flex items-center gap-2 border-b border-subtle bg-toolbar px-3",
        wrapperClassName,
      )}
    >
      <Search className="size-4 shrink-0 text-muted" aria-hidden="true" />
      <Command.Input
        ref={ref}
        data-slot="command-palette-input"
        className={cn(
          "h-10 min-w-0 flex-1 bg-transparent text-sm text-primary outline-none placeholder:text-muted",
          className,
        )}
        {...props}
      />
    </div>
  );
});

export const CommandPaletteList = React.forwardRef<
  React.ComponentRef<typeof Command.List>,
  React.ComponentPropsWithoutRef<typeof Command.List>
>(function CommandPaletteList({ className, ...props }, ref) {
  return (
    <Command.List
      ref={ref}
      className={cn("max-h-80 overflow-y-auto overflow-x-hidden p-1", className)}
      {...props}
    />
  );
});

export const CommandPaletteEmpty = React.forwardRef<
  React.ComponentRef<typeof Command.Empty>,
  React.ComponentPropsWithoutRef<typeof Command.Empty>
>(function CommandPaletteEmpty({ className, ...props }, ref) {
  return (
    <Command.Empty
      ref={ref}
      className={cn("px-3 py-6 text-center text-xs text-muted", className)}
      {...props}
    />
  );
});

export const CommandPaletteGroup = React.forwardRef<
  React.ComponentRef<typeof Command.Group>,
  React.ComponentPropsWithoutRef<typeof Command.Group>
>(function CommandPaletteGroup({ className, ...props }, ref) {
  return (
    <Command.Group
      ref={ref}
      className={cn(
        "mb-1 last:mb-0 [&_[cmdk-group-heading]]:px-2 [&_[cmdk-group-heading]]:py-1 [&_[cmdk-group-heading]]:text-xs [&_[cmdk-group-heading]]:font-semibold [&_[cmdk-group-heading]]:uppercase [&_[cmdk-group-heading]]:tracking-wide [&_[cmdk-group-heading]]:text-muted",
        className,
      )}
      {...props}
    />
  );
});

export interface CommandPaletteItemProps
  extends React.ComponentPropsWithoutRef<typeof Command.Item> {
  shortcut?: string;
  icon?: React.ReactNode;
}

export const CommandPaletteItem = React.forwardRef<
  React.ComponentRef<typeof Command.Item>,
  CommandPaletteItemProps
>(function CommandPaletteItem({
  className,
  shortcut,
  icon,
  children,
  onSelect,
  ...props
}, ref) {
  const close = React.useContext(CommandPaletteCloseContext);
  const handleSelect = React.useCallback(
    (value: string) => {
      onSelect?.(value);
      close?.();
    },
    [onSelect, close],
  );
  return (
    <Command.Item
      ref={ref}
      data-slot="command-palette-item"
      className={cn(
        "flex cursor-default select-none items-center gap-2 rounded-sm px-2 py-1.5 text-xs text-primary outline-none transition-colors data-[disabled=true]:pointer-events-none data-[disabled=true]:opacity-50 data-[selected=true]:bg-selected data-[selected=true]:text-primary [&_svg]:size-3.5 [&_svg]:shrink-0 [&_svg]:text-secondary",
        className,
      )}
      onSelect={handleSelect}
      {...props}
    >
      {icon}
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {shortcut ? (
        <kbd className="ml-auto shrink-0 rounded-sm border border-default bg-panel px-1 py-0.5 font-mono text-[10px] text-muted">
          {shortcut}
        </kbd>
      ) : null}
    </Command.Item>
  );
});

export const CommandPaletteSeparator = React.forwardRef<
  React.ComponentRef<typeof Command.Separator>,
  React.ComponentPropsWithoutRef<typeof Command.Separator>
>(function CommandPaletteSeparator({ className, ...props }, ref) {
  return (
    <Command.Separator
      ref={ref}
      className={cn("my-1 h-px bg-subtle", className)}
      {...props}
    />
  );
});

export function CommandPaletteFooter({
  className,
  ...props
}: React.HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      data-slot="command-palette-footer"
      className={cn(
        "flex items-center justify-between gap-3 border-t border-subtle bg-toolbar px-3 py-1.5 text-[10px] text-muted",
        className,
      )}
      {...props}
    />
  );
}

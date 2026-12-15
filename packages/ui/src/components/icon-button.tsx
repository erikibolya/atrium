import * as React from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "../lib/cn";

export const iconButtonVariants = cva(
  "inline-flex shrink-0 select-none items-center justify-center rounded-sm transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring focus-visible:ring-offset-1 focus-visible:ring-offset-panel disabled:pointer-events-none disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        ghost: "bg-transparent text-secondary hover:bg-hover hover:text-primary",
        secondary:
          "border border-default bg-panel-raised text-primary hover:bg-hover active:bg-active",
        brand: "bg-brand text-on-brand hover:bg-brand-hover active:bg-brand-active",
        danger: "bg-transparent text-danger hover:bg-danger-bg",
      },
      size: {
        xs: "h-5 w-5 [&_svg]:size-3",
        sm: "h-6 w-6 [&_svg]:size-3.5",
        md: "h-7 w-7 [&_svg]:size-3.5",
        lg: "h-8 w-8 [&_svg]:size-4",
      },
    },
    defaultVariants: {
      variant: "ghost",
      size: "sm",
    },
  },
);

export type IconButtonVariant = NonNullable<VariantProps<typeof iconButtonVariants>["variant"]>;
export type IconButtonSize = NonNullable<VariantProps<typeof iconButtonVariants>["size"]>;

export interface IconButtonProps
  extends Omit<React.ButtonHTMLAttributes<HTMLButtonElement>, "aria-label">,
    VariantProps<typeof iconButtonVariants> {
  /** Accessible name; required because icon buttons have no visible text. */
  label: string;
  /** Optional visible tooltip text; defaults to no tooltip (use Tooltip around it). */
  children: React.ReactNode;
}

export const IconButton = React.forwardRef<HTMLButtonElement, IconButtonProps>(
  function IconButton(
    { className, variant, size, label, type, children, ...props },
    ref,
  ) {
    return (
      <button
        ref={ref}
        type={type ?? "button"}
        aria-label={label}
        title={undefined}
        className={cn(iconButtonVariants({ variant, size }), className)}
        {...props}
      >
        {children}
      </button>
    );
  },
);

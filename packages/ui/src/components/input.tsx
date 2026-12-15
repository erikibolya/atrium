import * as React from "react";
import { ChevronDown } from "lucide-react";
import { cn } from "../lib/cn";

const fieldBase =
  "w-full rounded-sm border border-default bg-input text-primary placeholder:text-muted transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring focus-visible:ring-offset-1 focus-visible:ring-offset-panel disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-danger";

const fieldSizes = {
  sm: "h-7 px-2 text-xs",
  md: "h-8 px-2.5 text-sm",
} as const;

export type FieldSize = keyof typeof fieldSizes;

export interface InputProps extends Omit<React.InputHTMLAttributes<HTMLInputElement>, "size"> {
  inputSize?: FieldSize;
}

export const Input = React.forwardRef<HTMLInputElement, InputProps>(function Input(
  { className, inputSize = "sm", type = "text", ...props },
  ref,
) {
  return (
    <input
      ref={ref}
      type={type}
      className={cn(fieldBase, fieldSizes[inputSize], className)}
      {...props}
    />
  );
});

export interface TextareaProps extends React.TextareaHTMLAttributes<HTMLTextAreaElement> {
  textareaSize?: FieldSize;
}

export const Textarea = React.forwardRef<HTMLTextAreaElement, TextareaProps>(
  function Textarea({ className, textareaSize = "sm", rows = 3, ...props }, ref) {
    return (
      <textarea
        ref={ref}
        rows={rows}
        className={cn(
          fieldBase,
          "min-h-16 resize-y py-1.5 leading-relaxed",
          textareaSize === "sm" ? "px-2 text-xs" : "px-2.5 text-sm",
          className,
        )}
        {...props}
      />
    );
  },
);

export interface SelectProps extends Omit<React.SelectHTMLAttributes<HTMLSelectElement>, "size"> {
  selectSize?: FieldSize;
  wrapperClassName?: string;
}

/**
 * Accessible native select styled with Atrium tokens. Wraps the native
 * element so keyboard interaction and mobile/menu behavior remain native.
 */
export const Select = React.forwardRef<HTMLSelectElement, SelectProps>(function Select(
  { className, wrapperClassName, selectSize = "sm", children, ...props },
  ref,
) {
  return (
    <span className={cn("relative inline-flex w-full items-center", wrapperClassName)}>
      <select
        ref={ref}
        className={cn(
          fieldBase,
          fieldSizes[selectSize],
          "appearance-none pr-7",
          className,
        )}
        {...props}
      >
        {children}
      </select>
      <ChevronDown
        aria-hidden="true"
        className="pointer-events-none absolute right-2 size-3 text-muted"
      />
    </span>
  );
});

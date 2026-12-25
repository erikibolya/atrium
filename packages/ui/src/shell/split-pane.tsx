import * as React from "react";
import { cn } from "../lib/cn";

export type SplitOrientation = "horizontal" | "vertical";

export interface SplitPaneProps {
  primary: React.ReactNode;
  secondary: React.ReactNode;
  /** Initial primary pane size as a percentage (0-100). Default 70. */
  defaultSize?: number;
  /** Controlled primary pane size percentage. */
  size?: number;
  onSizeChange?: (size: number) => void;
  /** Minimum primary pane size percentage. Default 15. */
  minSize?: number;
  /** Maximum primary pane size percentage. Default 85. */
  maxSize?: number;
  /** horizontal = side-by-side columns; vertical = stacked rows. */
  orientation?: SplitOrientation;
  separatorLabel?: string;
  className?: string;
  primaryClassName?: string;
  secondaryClassName?: string;
}

function clamp(value: number, min: number, max: number): number {
  if (Number.isNaN(value)) return min;
  return Math.min(max, Math.max(min, value));
}

function roundSize(value: number): number {
  return Math.round(value * 10) / 10;
}

/**
 * Accessible resizable split layout with pointer dragging and keyboard
 * resizing on the separator (Arrow keys, Shift for larger steps, Home/End).
 */
export function SplitPane({
  primary,
  secondary,
  defaultSize = 70,
  size: controlledSize,
  onSizeChange,
  minSize = 15,
  maxSize = 85,
  orientation = "horizontal",
  separatorLabel = "Resize panels",
  className,
  primaryClassName,
  secondaryClassName,
}: SplitPaneProps) {
  const [internalSize, setInternalSize] = React.useState(() =>
    clamp(defaultSize, minSize, maxSize),
  );
  const [dragging, setDragging] = React.useState(false);
  const containerRef = React.useRef<HTMLDivElement>(null);
  const rectRef = React.useRef<{ left: number; top: number; width: number; height: number } | null>(
    null,
  );
  const separatorRef = React.useRef<HTMLDivElement>(null);

  const currentSize = clamp(controlledSize ?? internalSize, minSize, maxSize);

  const commitSize = React.useCallback(
    (next: number) => {
      const clamped = roundSize(clamp(next, minSize, maxSize));
      if (controlledSize === undefined) {
        setInternalSize(clamped);
      }
      onSizeChange?.(clamped);
    },
    [controlledSize, maxSize, minSize, onSizeChange],
  );

  React.useEffect(() => {
    if (!dragging) return;
    const handlePointerMove = (event: PointerEvent) => {
      const rect = rectRef.current;
      if (!rect) return;
      const total = orientation === "horizontal" ? rect.width : rect.height;
      if (total <= 0) return;
      const offset =
        orientation === "horizontal" ? event.clientX - rect.left : event.clientY - rect.top;
      commitSize((offset / total) * 100);
    };
    const stopDragging = () => {
      setDragging(false);
      rectRef.current = null;
    };
    window.addEventListener("pointermove", handlePointerMove);
    window.addEventListener("pointerup", stopDragging);
    window.addEventListener("pointercancel", stopDragging);
    return () => {
      window.removeEventListener("pointermove", handlePointerMove);
      window.removeEventListener("pointerup", stopDragging);
      window.removeEventListener("pointercancel", stopDragging);
    };
  }, [dragging, orientation, commitSize]);

  const handlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    const rect = containerRef.current?.getBoundingClientRect();
    if (!rect) return;
    rectRef.current = { left: rect.left, top: rect.top, width: rect.width, height: rect.height };
    event.preventDefault();
    separatorRef.current?.focus();
    setDragging(true);
  };

  const handleKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? 10 : 2;
    const decreaseKey = orientation === "horizontal" ? "ArrowLeft" : "ArrowUp";
    const increaseKey = orientation === "horizontal" ? "ArrowRight" : "ArrowDown";
    if (event.key === decreaseKey) {
      event.preventDefault();
      commitSize(currentSize - step);
    } else if (event.key === increaseKey) {
      event.preventDefault();
      commitSize(currentSize + step);
    } else if (event.key === "Home") {
      event.preventDefault();
      commitSize(minSize);
    } else if (event.key === "End") {
      event.preventDefault();
      commitSize(maxSize);
    }
  };

  const primaryPercent = currentSize;
  const secondaryPercent = Math.max(0, 100 - currentSize);
  const template = `${primaryPercent}fr 5px ${secondaryPercent}fr`;

  const style: React.CSSProperties =
    orientation === "horizontal"
      ? { gridTemplateColumns: template }
      : { gridTemplateRows: template };

  return (
    <div
      ref={containerRef}
      data-slot="split-pane"
      data-orientation={orientation}
      data-dragging={dragging ? "true" : "false"}
      className={cn("grid min-h-0 min-w-0 flex-1 overflow-hidden", className)}
      style={style}
    >
      <div
        data-slot="split-primary"
        className={cn("min-h-0 min-w-0 overflow-hidden", primaryClassName)}
      >
        {primary}
      </div>
      <div
        ref={separatorRef}
        role="separator"
        tabIndex={0}
        aria-label={separatorLabel}
        aria-orientation={orientation === "horizontal" ? "vertical" : "horizontal"}
        aria-valuemin={minSize}
        aria-valuemax={maxSize}
        aria-valuenow={currentSize}
        data-slot="split-separator"
        onPointerDown={handlePointerDown}
        onKeyDown={handleKeyDown}
        onDoubleClick={() => commitSize(clamp(defaultSize, minSize, maxSize))}
        className={cn(
          "group relative flex touch-none select-none items-center justify-center bg-subtle outline-none transition-colors hover:bg-strong focus-visible:bg-strong focus-visible:ring-2 focus-visible:ring-focus-ring",
          orientation === "horizontal" ? "cursor-col-resize" : "cursor-row-resize",
        )}
      >
        <span
          aria-hidden="true"
          className={cn(
            "rounded-full bg-strong opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100",
            orientation === "horizontal" ? "h-6 w-0.5" : "h-0.5 w-6",
          )}
        />
      </div>
      <div
        data-slot="split-secondary"
        className={cn("min-h-0 min-w-0 overflow-hidden", secondaryClassName)}
      >
        {secondary}
      </div>
    </div>
  );
}

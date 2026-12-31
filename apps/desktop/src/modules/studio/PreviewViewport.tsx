import * as React from "react";
import { useStudioI18n } from "./i18n";

export const VIEWPORT_BOUNDS = { min: 240, max: 7680 };
export type ZoomValue = "fit" | "100" | "75" | "50";

export interface PreviewViewportProps {
  width: number;
  height: number;
  preset: string;
  zoom: ZoomValue;
  onWidth?: (width: number) => void;
}

// Keep the iframe's layout viewport at the requested size. Only the displayed
// pixels scale with the panel, so desktop breakpoints also work in small cards.
export function PreviewViewport({
  width, height, preset, zoom, onWidth, children,
}: React.PropsWithChildren<PreviewViewportProps>) {
  const { t } = useStudioI18n();
  const host = React.useRef<HTMLDivElement>(null);
  const [fit, setFit] = React.useState(1);
  const [resizing, setResizing] = React.useState(false);
  const drag = React.useRef<{ id: number; x: number; width: number; scale: number } | null>(null);
  const inset = onWidth ? 10 : 2;
  React.useLayoutEffect(() => {
    const node = host.current;
    if (!node || zoom !== "fit") return;
    const resize = () => {
      const availableWidth = node.clientWidth - inset * 2;
      const availableHeight = node.clientHeight - inset * 2;
      if (availableWidth > 0 && availableHeight > 0) {
        setFit(Math.min(1, availableWidth / width, availableHeight / height));
      }
    };
    resize();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(resize);
    observer.observe(node);
    return () => observer.disconnect();
  }, [zoom, width, height, inset]);
  const scale = zoom === "fit" ? fit : Number(zoom) / 100;
  const keyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? 100 : 20;
    const target = {
      ArrowLeft: width - step, ArrowRight: width + step,
      Home: VIEWPORT_BOUNDS.min, End: VIEWPORT_BOUNDS.max,
    };
    if (!Object.hasOwn(target, event.key)) return;
    event.preventDefault();
    onWidth?.(target[event.key as keyof typeof target]);
  };

  return (
    <div ref={host} data-preview-scroll className="flex h-full w-full overflow-auto" style={{ padding: inset }}>
      <div className="relative m-auto shrink-0">
        {/* Clip the original layout box so it cannot produce phantom scrollbars after scaling. */}
        <div
          data-preview-frame-wrap="true"
          className="overflow-clip rounded-sm ring-1 ring-subtle shadow-[var(--atrium-shadow-panel)]"
          style={{ width: Math.ceil(width * scale), height: Math.ceil(height * scale) }}
        >
          <div
            data-preview-viewport="true"
            className={resizing ? "pointer-events-none" : undefined}
            data-preview-width={width}
            data-preview-height={height}
            data-viewport-preset={preset}
            data-zoom={zoom}
            style={{ width, height, transform: scale === 1 ? undefined : `scale(${scale})`, transformOrigin: "top left" }}
          >
            {children}
          </div>
        </div>
        {onWidth && <div
          role="separator"
          aria-orientation="vertical"
          aria-label={t("studio.viewport.resize")}
          aria-valuemin={VIEWPORT_BOUNDS.min}
          aria-valuemax={VIEWPORT_BOUNDS.max}
          aria-valuenow={width}
          tabIndex={0}
          data-preview-resizer="true"
          onKeyDown={keyDown}
          onPointerDown={event => {
            if (!event.isPrimary || event.button !== 0 || drag.current) return;
            event.preventDefault();
            event.currentTarget.setPointerCapture(event.pointerId);
            drag.current = { id: event.pointerId, x: event.clientX, width, scale };
            // A sandboxed frame can live in another renderer process. Keep hit
            // testing in the stage while the pointer crosses the iframe.
            setResizing(true);
          }}
          onPointerMove={event => {
            const start = drag.current;
            if (start?.id === event.pointerId) onWidth(start.width + (event.clientX - start.x) / start.scale);
          }}
          onLostPointerCapture={event => {
            if (drag.current?.id === event.pointerId) {
              drag.current = null;
              setResizing(false);
            }
          }}
          className="absolute -right-2 top-0 h-full w-2 cursor-col-resize touch-none select-none rounded-sm bg-subtle outline-none transition-colors hover:bg-strong focus-visible:bg-strong focus-visible:ring-2 focus-visible:ring-focus-ring motion-reduce:transition-none"
        />}
      </div>
    </div>
  );
}

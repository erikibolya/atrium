import * as React from "react";
import {
  ArrowUpRight,
  Circle,
  MapPin,
  Maximize2,
  MousePointer2,
  Pencil,
  Redo2,
  Square,
  Trash2,
  Undo2,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import {
  MAX_NOTE_LENGTH,
  PIN_RADIUS_FRACTION,
  annotationVisibleAt,
  buildRenderPlan,
  hitTestAnnotations,
  type Annotation,
  type Point,
} from "@atrium/annotations";
import { Badge, IconButton, Textarea, cn } from "@atrium/ui";
import {
  CAPTURE_ANNOTATION_COLORS,
  MAX_ZOOM,
  MIN_ZOOM,
  annotationDisplayName,
  canRedo,
  canUndo,
  clampZoom,
  createAnnotationFromDrag,
  defaultAnnotationStyle,
  deleteAnnotation,
  dragNormalizedRect,
  pointerToNormalized,
  redo,
  selectAnnotation,
  toolForKey,
  toolShortcut,
  undo,
  addShape,
  zoomIn,
  zoomOut,
  type AnnotationEditorState,
  type CaptureAnnotationColor,
} from "./annotation-state";
import type { CaptureMessageKey } from "./catalog";
import { useCaptureI18n } from "./i18n";
import { VideoControls, useVideoPreview, type VideoNavigation } from "./VideoPreview";
import type { CaptureTool, DesktopCaptureDraft } from "./types";

export interface CaptureEditorProps {
  draft: DesktopCaptureDraft;
  editorState: AnnotationEditorState;
  onEditorChange: (next: AnnotationEditorState) => void;
  summary: string;
  onSummaryChange: (next: string) => void;
  tool: CaptureTool;
  onToolChange: (tool: CaptureTool) => void;
  colorKey: CaptureAnnotationColor["key"];
  onColorChange: (key: CaptureAnnotationColor["key"]) => void;
  zoom: number;
  onZoomChange: (zoom: number) => void;
  onNotice?: (key: CaptureMessageKey) => void;
  onVideoNavigation?: (player: VideoNavigation | null) => void;
  viewportRef?: React.Ref<HTMLDivElement>;
}

type DragState =
  | { kind: "draw"; start: Point; current: Point; points: Point[]; time?: Annotation["time"] }
  | {
      kind: "pan";
      clientX: number;
      clientY: number;
      originX: number;
      originY: number;
      moved: boolean;
    };

const PREVIEW_ID = "00000000-0000-7000-8000-000000000000";

const TOOL_ORDER: readonly {
  tool: CaptureTool;
  icon: React.ComponentType<{ className?: string; "aria-hidden"?: boolean | "true" | "false" }>;
  labelKey: CaptureMessageKey;
  key?: string;
}[] = [
  { tool: "select", icon: MousePointer2, labelKey: "capture.tool.select" },
  { tool: "rectangle", icon: Square, labelKey: "capture.tool.rectangle" },
  { tool: "ellipse", icon: Circle, labelKey: "capture.tool.ellipse" },
  { tool: "arrow", icon: ArrowUpRight, labelKey: "capture.tool.arrow" },
  { tool: "freehand", icon: Pencil, labelKey: "capture.tool.freehand" },
  { tool: "pin", icon: MapPin, labelKey: "capture.tool.pin" },
];

const COLOR_LABEL_KEYS: Record<CaptureAnnotationColor["key"], CaptureMessageKey> = {
  red: "capture.editor.color.red",
  yellow: "capture.editor.color.yellow",
  green: "capture.editor.color.green",
  blue: "capture.editor.color.blue",
};

function arrowHeadPoints(from: Point, to: Point, headSize: number, strokeWidth: number): string {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const length = Math.hypot(dx, dy);
  if (length < 1e-6) return `${to.x},${to.y}`;
  const ux = dx / length;
  const uy = dy / length;
  const px = -uy;
  const py = ux;
  const size = Math.max(headSize, strokeWidth * 2);
  const baseX = to.x - ux * size;
  const baseY = to.y - uy * size;
  const half = size * 0.45;
  return [
    `${to.x},${to.y}`,
    `${baseX + px * half},${baseY + py * half}`,
    `${baseX - px * half},${baseY - py * half}`,
  ].join(" ");
}

export function CaptureEditor({
  draft,
  editorState,
  onEditorChange,
  summary,
  onSummaryChange,
  tool,
  onToolChange,
  colorKey,
  onColorChange,
  zoom,
  onZoomChange,
  onNotice,
  onVideoNavigation,
  viewportRef,
}: CaptureEditorProps) {
  const { t, formatBytes, formatDate } = useCaptureI18n();
  const surfaceRef = React.useRef<HTMLDivElement | null>(null);
  const [drag, setDrag] = React.useState<DragState | null>(null);
  const [pan, setPan] = React.useState({ x: 0, y: 0 });
  const dragRef = React.useRef<DragState | null>(null);
  dragRef.current = drag;
  const editorStateRef = React.useRef(editorState);
  editorStateRef.current = editorState;
  const isVideo = draft.kind === "video";
  const cancelDraw = React.useCallback(() => {
    dragRef.current = null;
    setDrag(null);
  }, []);
  const player = useVideoPreview(draft, cancelDraw, onVideoNavigation);
  const frameReady = !isVideo || player.ready;

  React.useEffect(() => {
    setPan({ x: 0, y: 0 });
    setDrag(null);
  }, [draft.draft_id]);

  const box = { width: draft.media.width, height: draft.media.height };
  const previewAnnotation = React.useMemo<Annotation | null>(() => {
    if (!drag || drag.kind !== "draw") return null;
    if (tool === "select") return null;
    try {
      return createAnnotationFromDrag(
        {
          tool,
          start: drag.start,
          end: drag.current,
          points: drag.points,
          style: defaultAnnotationStyle(colorKey),
          id: PREVIEW_ID,
          kind: draft.kind,
          durationMs: draft.media.duration_ms,
          time: drag.time,
        },
        editorState.annotations,
      );
    } catch {
      return null;
    }
  }, [colorKey, drag, draft.kind, draft.media.duration_ms, editorState.annotations, tool]);

  const allAnnotations = React.useMemo<Annotation[]>(
    () =>
      previewAnnotation
        ? [...editorState.annotations, previewAnnotation]
        : editorState.annotations,
    [editorState.annotations, previewAnnotation],
  );
  const plan = React.useMemo(
    () =>
      buildRenderPlan({
        width: box.width,
        height: box.height,
        annotations: allAnnotations,
      }),
    [allAnnotations, box.height, box.width],
  );
  // Keep the natural-pixel geometry stable during playback. Visibility,
  // selection and pointer hit testing use the same marker/range semantics.
  const annotationsById = React.useMemo(
    () => new Map(allAnnotations.map(item => [item.id, item])), [allAnnotations],
  );
  const visible = (item: Annotation) => frameReady && annotationVisibleAt(item, player.position);
  const selected = editorState.annotations.find(item => item.id === editorState.selectedId && visible(item)) ?? null;
  React.useLayoutEffect(() => {
    if (editorState.selectedId && !selected) onEditorChange(selectAnnotation(editorState, null));
  }, [editorState, onEditorChange, selected]);

  const commit = React.useCallback(
    (next: AnnotationEditorState) => {
      onEditorChange(next);
    },
    [onEditorChange],
  );

  const pointFromEvent = React.useCallback(
    (clientX: number, clientY: number): Point => {
      const rect = surfaceRef.current?.getBoundingClientRect();
      if (!rect) return { x: 0, y: 0 };
      return pointerToNormalized(
        { left: rect.left, top: rect.top, width: rect.width, height: rect.height },
        clientX,
        clientY,
      );
    },
    [],
  );

  const handlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 && event.button !== 1) return;
    const atMs = isVideo ? player.pauseAtFrame() : 0;
    if (atMs === null) return;
    const time = isVideo ? { at_ms: atMs } : undefined;
    const point = pointFromEvent(event.clientX, event.clientY);
    try {
      event.currentTarget.setPointerCapture(event.pointerId);
    } catch {
      // jsdom/pointer capture may be unavailable; drawing still works via bubbling.
    }
    if (tool === "select") {
      const candidates = isVideo
        ? editorState.annotations.filter(item => annotationVisibleAt(item, atMs))
        : editorState.annotations;
      const hit = hitTestAnnotations(candidates, point, 0.02);
      if (hit) {
        commit(selectAnnotation(editorState, hit.id));
        setDrag(null);
        return;
      }
      if (zoom !== 1) {
        setDrag({
          kind: "pan",
          clientX: event.clientX,
          clientY: event.clientY,
          originX: pan.x,
          originY: pan.y,
          moved: false,
        });
        return;
      }
      commit(selectAnnotation(editorState, null));
      setDrag(null);
      return;
    }
    if (tool === "pin") {
      try {
        const result = addShape(editorState, {
          tool: "pin",
          start: point,
          end: point,
          style: defaultAnnotationStyle(colorKey),
          kind: draft.kind,
          durationMs: draft.media.duration_ms,
          time,
        });
        commit(result.state);
      } catch {
        onNotice?.("capture.error.provider");
      }
      return;
    }
    setDrag({ kind: "draw", start: point, current: point, points: [point], time });
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    const active = dragRef.current;
    if (!active) return;
    if (active.kind === "pan") {
      const dx = event.clientX - active.clientX;
      const dy = event.clientY - active.clientY;
      setPan({
        x: active.originX + dx,
        y: active.originY + dy,
      });
      if (!active.moved && Math.abs(dx) + Math.abs(dy) > 2) {
        setDrag({ ...active, moved: true });
      }
      return;
    }
    const point = pointFromEvent(event.clientX, event.clientY);
    if (tool === "freehand") {
      const last = active.points[active.points.length - 1];
      const nextPoints =
        !last || Math.hypot(point.x - last.x, point.y - last.y) >= 0.002
          ? [...active.points, point]
          : active.points;
      setDrag({ ...active, current: point, points: nextPoints });
    } else {
      setDrag({ ...active, current: point });
    }
  };

  const handlePointerUp = (event: React.PointerEvent<HTMLDivElement>) => {
    const active = dragRef.current;
    setDrag(null);
    if (!active) return;
    if (active.kind === "pan") {
      if (!active.moved) commit(selectAnnotation(editorState, null));
      return;
    }
    const point = pointFromEvent(event.clientX, event.clientY);
    if (tool === "freehand") {
      const points =
        active.points.length >= 2 ? active.points : [active.start, point];
      try {
        const result = addShape(editorState, {
          tool: "freehand",
          start: active.start,
          end: point,
          points,
          style: defaultAnnotationStyle(colorKey),
          kind: draft.kind,
          durationMs: draft.media.duration_ms,
          time: active.time,
        });
        commit(result.state);
      } catch {
        // Ignore invalid tiny strokes.
      }
      return;
    }
    if (tool === "rectangle" || tool === "ellipse") {
      const rect = dragNormalizedRect(active.start, point);
      if (rect.width <= 0 || rect.height <= 0) return;
    }
    if (tool === "select") return;
    try {
      const result = addShape(editorState, {
        tool: tool as Exclude<CaptureTool, "select" | "pin">,
        start: active.start,
        end: point,
        style: defaultAnnotationStyle(colorKey),
        kind: draft.kind,
        durationMs: draft.media.duration_ms,
        time: active.time,
      });
      commit(result.state);
    } catch {
      // Zero-size drags are ignored silently; validation errors keep editor state unchanged.
    }
  };

  React.useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target?.closest?.('[role="dialog"]')) return;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable)
      ) {
        return;
      }
      const lower = event.key.toLowerCase();
      if ((event.ctrlKey || event.metaKey) && lower === "z") {
        event.preventDefault();
        const next = event.shiftKey ? redo(editorStateRef.current) : undo(editorStateRef.current);
        onEditorChange(next);
        return;
      }
      if ((event.ctrlKey || event.metaKey) && lower === "y") {
        event.preventDefault();
        onEditorChange(redo(editorStateRef.current));
        return;
      }
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      if (event.key === "Delete" || event.key === "Backspace") {
        if (editorStateRef.current.selectedId) {
          event.preventDefault();
          onEditorChange(deleteAnnotation(editorStateRef.current));
        }
        return;
      }
      if (event.key === "Escape") {
        setDrag(null);
        onEditorChange(selectAnnotation(editorStateRef.current, null));
        return;
      }
      if (event.key === "+" || event.key === "=") {
        event.preventDefault();
        onZoomChange(zoomIn(zoom));
        return;
      }
      if (event.key === "-") {
        event.preventDefault();
        onZoomChange(zoomOut(zoom));
        return;
      }
      if (event.key === "0") {
        event.preventDefault();
        onZoomChange(1);
        setPan({ x: 0, y: 0 });
        return;
      }
      const nextTool = toolForKey(event.key);
      if (nextTool) onToolChange(nextTool);
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [onEditorChange, onToolChange, onZoomChange, zoom]);

  const scale = zoom;
  const selectedBounds = selected
    ? (() => {
        const bounds = (() => {
          if (selected.type === "rectangle" || selected.type === "ellipse") {
            return { x: selected.x, y: selected.y, width: selected.width, height: selected.height };
          }
          if (selected.type === "pin") {
            const r = PIN_RADIUS_FRACTION;
            return { x: selected.x - r, y: selected.y - r, width: r * 2, height: r * 2 };
          }
          if (selected.type === "arrow") {
            return {
              x: Math.min(selected.from.x, selected.to.x),
              y: Math.min(selected.from.y, selected.to.y),
              width: Math.abs(selected.to.x - selected.from.x),
              height: Math.abs(selected.to.y - selected.from.y),
            };
          }
          if (selected.points.length === 0) return null;
          let minX = 1;
          let minY = 1;
          let maxX = 0;
          let maxY = 0;
          for (const point of selected.points) {
            minX = Math.min(minX, point.x);
            minY = Math.min(minY, point.y);
            maxX = Math.max(maxX, point.x);
            maxY = Math.max(maxY, point.y);
          }
          return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
        })();
        if (!bounds) return null;
        return {
          x: bounds.x * box.width,
          y: bounds.y * box.height,
          width: bounds.width * box.width,
          height: bounds.height * box.height,
        };
      })()
    : null;

  return (
    <section
      data-testid="capture-editor"
      aria-label={t("capture.editor.title")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas"
    >
      <div className="flex h-8 shrink-0 items-center gap-2 border-b border-subtle bg-toolbar px-2">
        <h2 className="truncate text-xs font-semibold text-primary">{t("capture.editor.title")}</h2>
        <span data-testid="capture-active-tool" aria-live="polite" className="shrink-0 text-xs font-medium text-brand">
          {t(`capture.tool.${tool}`)}
        </span>
        <Badge variant="outline">{draft.media.mime}</Badge>
        <span className="hidden truncate text-xs text-muted md:inline">
          {t("capture.editor.media", {
            width: draft.media.width,
            height: draft.media.height,
            mime: draft.media.mime,
            size: formatBytes(draft.media.size_bytes),
          })}
        </span>
        <span className="ml-auto hidden truncate text-xs text-muted sm:inline">
          {t("capture.editor.captured", { when: formatDate(draft.created_at) })}
        </span>
      </div>

      <div className="flex min-h-0 flex-1">
        <div
          role="toolbar"
          aria-label={t("capture.editor.tools.aria")}
          aria-orientation="vertical"
          className="flex min-h-0 w-12 shrink-0 flex-col items-center gap-0.5 overflow-y-auto border-r border-subtle bg-panel py-1 [&>*]:shrink-0"
        >
          {TOOL_ORDER.map((item) => {
            const Icon = item.icon;
            const active = tool === item.tool;
            const shortcut = toolShortcut(item.tool);
            return (
              <IconButton
                key={item.tool}
                label={`${t(item.labelKey)} (${shortcut.toUpperCase()})`}
                title={`${t(item.labelKey)} (${shortcut.toUpperCase()})`}
                variant={active ? "secondary" : "ghost"}
                size="md"
                aria-pressed={active}
                disabled={!frameReady}
                data-tool={item.tool}
                className={cn(
                  "relative",
                  active && "border-brand bg-selected text-primary",
                )}
                onClick={() => onToolChange(item.tool)}
              >
                <Icon className="size-3.5" aria-hidden="true" />
              </IconButton>
            );
          })}
          <span aria-hidden="true" className="my-1 h-px w-6 bg-subtle" />
          <div
            role="group"
            aria-label={t("capture.editor.colors.aria")}
            className="flex flex-col items-center gap-1 py-0.5"
          >
            {CAPTURE_ANNOTATION_COLORS.map((color) => {
              const active = colorKey === color.key;
              return (
                <button
                  key={color.key}
                  type="button"
                  aria-label={t(COLOR_LABEL_KEYS[color.key])}
                  aria-pressed={active}
                  title={t(COLOR_LABEL_KEYS[color.key])}
                  data-color={color.key}
                  onClick={() => onColorChange(color.key)}
                  className={cn(
                    "size-4 rounded-full border-2 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                    color.className,
                    active ? "border-primary" : "border-transparent",
                  )}
                />
              );
            })}
          </div>
        </div>

        <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
          <div className="flex h-8 shrink-0 items-center gap-1 border-b border-subtle bg-panel px-2">
            <IconButton
              label={t("capture.editor.undo")}
              title={`${t("capture.editor.undo")} (Ctrl+Z)`}
              variant="ghost"
              size="md"
              disabled={!canUndo(editorState)}
              onClick={() => commit(undo(editorState))}
            >
              <Undo2 aria-hidden="true" />
            </IconButton>
            <IconButton
              label={t("capture.editor.redo")}
              title={`${t("capture.editor.redo")} (Ctrl+Y)`}
              variant="ghost"
              size="md"
              disabled={!canRedo(editorState)}
              onClick={() => commit(redo(editorState))}
            >
              <Redo2 aria-hidden="true" />
            </IconButton>
            <IconButton
              label={t("capture.editor.delete")}
              title={`${t("capture.editor.delete")} (Delete)`}
              variant="ghost"
              size="md"
              disabled={!selected}
              onClick={() => commit(deleteAnnotation(editorState))}
            >
              <Trash2 aria-hidden="true" />
            </IconButton>
            <span aria-hidden="true" className="mx-1 h-4 w-px bg-subtle" />
            <IconButton
              label={t("capture.editor.zoomOut")}
              variant="ghost"
              size="md"
              disabled={zoom <= MIN_ZOOM}
              onClick={() => onZoomChange(clampZoom(zoomOut(zoom)))}
            >
              <ZoomOut aria-hidden="true" />
            </IconButton>
            <span
              className="min-w-16 text-center font-mono text-xs text-secondary"
              data-testid="capture-zoom-label"
            >
              {t("capture.editor.zoomValue", { percent: Math.round(zoom * 100) })}
            </span>
            <IconButton
              label={t("capture.editor.zoomIn")}
              variant="ghost"
              size="md"
              disabled={zoom >= MAX_ZOOM}
              onClick={() => onZoomChange(clampZoom(zoomIn(zoom)))}
            >
              <ZoomIn aria-hidden="true" />
            </IconButton>
            <IconButton
              label={t("capture.editor.zoomReset")}
              variant="ghost"
              size="md"
              onClick={() => {
                onZoomChange(1);
                setPan({ x: 0, y: 0 });
              }}
            >
              <Maximize2 aria-hidden="true" />
            </IconButton>
            <span className="ml-auto truncate text-xs text-muted" data-testid="capture-selection-label">
              {selected
                ? t("capture.editor.selected", { name: annotationDisplayName(selected, t) })
                : t("capture.editor.noSelection")}
            </span>
          </div>

          <div ref={viewportRef} className="flex min-h-0 flex-1 flex-col">
          <div
            className="relative flex min-h-64 flex-1 items-center justify-center overflow-auto bg-canvas p-4 [container-type:size] lg:min-h-0"
            data-testid="capture-stage"
          >
            <div
              className="relative"
              data-testid="capture-canvas-transform"
              data-zoom={zoom}
              data-pan-x={pan.x}
              data-pan-y={pan.y}
              style={{
                // Fit both dimensions before applying the user's zoom and pan.
                width: `min(100%, 960px, 100cqh * ${box.width / box.height})`,
                transform: `translate(${pan.x}px, ${pan.y}px) scale(${scale})`,
                transformOrigin: "center center",
              }}
            >
              <div
                ref={surfaceRef}
                data-testid="capture-surface"
                className="relative w-full select-none overflow-hidden rounded-sm bg-panel-raised shadow-[var(--atrium-shadow-panel)] ring-1 ring-default"
                style={{ aspectRatio: `${box.width} / ${box.height}` }}
                onPointerDown={handlePointerDown}
                onPointerMove={handlePointerMove}
                onPointerUp={handlePointerUp}
                onPointerCancel={() => setDrag(null)}
              >
                {isVideo ? (
                  <video
                    {...player.videoProps}
                    hidden={player.failed}
                    data-testid="capture-video-preview"
                    aria-label={t("capture.video.preview")}
                    className="pointer-events-none absolute inset-0 h-full w-full object-contain"
                  />
                ) : (
                  <img
                    data-testid="capture-frozen-image"
                    src={draft.media_data_url}
                    alt={t("capture.canvas.scrim")}
                    draggable={false}
                    className="pointer-events-none absolute inset-0 h-full w-full select-none object-contain"
                  />
                )}
                <svg
                  role="img"
                  aria-label={t(isVideo ? "capture.video.overlay" : "capture.canvas.aria")}
                  viewBox={`0 0 ${box.width} ${box.height}`}
                  preserveAspectRatio="none"
                  className="absolute inset-0 h-full w-full touch-none"
                >
                  {plan.ops.map((op) => {
                    const isPreview = op.id === PREVIEW_ID;
                    const annotation = annotationsById.get(op.id);
                    if (!annotation || !visible(annotation)) return null;
                    const selectedAnnotation = !isPreview && op.id === editorState.selectedId;
                    const shared = {
                      "data-annotation-id": isPreview ? undefined : op.id,
                      "data-annotation-type": annotation.type,
                      "data-selected": selectedAnnotation ? "true" : undefined,
                      "data-preview": isPreview ? "true" : undefined,
                      className: "pointer-events-none",
                    } as const;
                    switch (op.kind) {
                      case "rectangle":
                        return (
                          <rect
                            key={`${op.id}-rect`}
                            {...shared}
                            x={op.x}
                            y={op.y}
                            width={op.width}
                            height={op.height}
                            fill="none"
                            stroke={op.color}
                            strokeWidth={op.strokeWidth}
                            opacity={op.opacity}
                          />
                        );
                      case "ellipse":
                        return (
                          <ellipse
                            key={`${op.id}-ellipse`}
                            {...shared}
                            cx={op.cx}
                            cy={op.cy}
                            rx={op.rx}
                            ry={op.ry}
                            fill="none"
                            stroke={op.color}
                            strokeWidth={op.strokeWidth}
                            opacity={op.opacity}
                          />
                        );
                      case "arrow": {
                        const head = arrowHeadPoints(op.from, op.to, op.headSize, op.strokeWidth);
                        return (
                          <g key={`${op.id}-arrow`} {...shared}>
                            <line
                              x1={op.from.x}
                              y1={op.from.y}
                              x2={op.to.x}
                              y2={op.to.y}
                              stroke={op.color}
                              strokeWidth={op.strokeWidth}
                              opacity={op.opacity}
                            />
                            <polygon points={head} fill={op.color} opacity={op.opacity} />
                          </g>
                        );
                      }
                      case "freehand":
                        return (
                          <polyline
                            key={`${op.id}-freehand`}
                            {...shared}
                            points={op.points.map((point) => `${point.x},${point.y}`).join(" ")}
                            fill="none"
                            stroke={op.color}
                            strokeWidth={op.strokeWidth}
                            opacity={op.opacity}
                            strokeLinecap="round"
                            strokeLinejoin="round"
                          />
                        );
                      case "pin":
                        return (
                          <g key={`${op.id}-pin`} {...shared}>
                            <circle
                              cx={op.x}
                              cy={op.y}
                              r={op.radius}
                              fill={op.color}
                              opacity={op.opacity}
                            />
                            <text
                              x={op.x}
                              y={op.y}
                              textAnchor="middle"
                              dominantBaseline="central"
                              style={{ fontSize: op.radius * 1.2 }}
                              fill="var(--atrium-on-brand)"
                              fontWeight={700}
                            >
                              {op.number}
                            </text>
                          </g>
                        );
                    }
                  })}
                  {selectedBounds ? (
                    <rect
                      data-testid="capture-selection-box"
                      x={selectedBounds.x}
                      y={selectedBounds.y}
                      width={selectedBounds.width}
                      height={selectedBounds.height}
                      fill="none"
                      stroke="var(--atrium-focus-ring)"
                      strokeWidth={2}
                      strokeDasharray="6 4"
                      vectorEffect="non-scaling-stroke"
                    />
                  ) : null}
                </svg>
              </div>
            </div>
          </div>
          {isVideo && <VideoControls player={player} />}
          </div>
        </div>
      </div>

      <div className="border-t border-subtle bg-panel px-2 py-1.5">
        <p className="mb-1 text-xs text-muted" data-testid="capture-keyboard-hint">
          {t("capture.editor.keyboardHint")}
        </p>
        <div className="flex items-start gap-2">
          <label htmlFor="capture-summary" className="w-20 shrink-0 pt-1 text-xs font-medium text-secondary">
            {t("capture.editor.summary")}
          </label>
          <Textarea
            id="capture-summary"
            value={summary}
            maxLength={MAX_NOTE_LENGTH}
            rows={2}
            placeholder={t("capture.editor.summaryPlaceholder")}
            onChange={(event) => onSummaryChange(event.target.value)}
            className="min-h-12"
          />
        </div>
      </div>
    </section>
  );
}

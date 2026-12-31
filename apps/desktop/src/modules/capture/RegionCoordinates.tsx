import * as React from "react";
import { useCaptureI18n } from "./i18n";
import type { CaptureDisplaySource, NormalizedRegion } from "./types";

type Size = { width: number; height: number };
const keys = ["x", "y", "width", "height"] as const;
type Fields = Partial<Record<typeof keys[number], string>>;

// GDI enumerates physical monitor bounds divided by the monitor's DPI scale.
export function displayPixels(source: CaptureDisplaySource | null): Size | null {
  if (!source) return null;
  const { bounds, scale_factor: scale } = source;
  if (!Number.isFinite(scale) || scale <= 0 || scale > 8) return null;
  const edges = [bounds.x, bounds.y, bounds.x + bounds.width, bounds.y + bounds.height];
  if (!edges.every(edge => Number.isFinite(edge) && edge * scale >= -2147483648 && edge * scale <= 2147483647)) return null;
  const width = Math.round(bounds.width * scale);
  const height = Math.round(bounds.height * scale);
  return width > 0 && height > 0 ? { width, height } : null;
}

// Round both edges as in the native capture plan, not the span independently.
export function dragFields(rect: NormalizedRegion, size: Size): Fields {
  const x = Math.round(rect.x * size.width);
  const y = Math.round(rect.y * size.height);
  return {
    x: String(x), y: String(y),
    width: String(Math.round((rect.x + rect.width) * size.width) - x),
    height: String(Math.round((rect.y + rect.height) * size.height) - y),
  };
}

function parse(fields: Fields, size: Size) {
  function field(key: typeof keys[number], min: number, max: number) {
    const raw = fields[key] ?? "";
    const value = Number(raw);
    const valid = /^\d+$/.test(raw) && Number.isSafeInteger(value) && value >= min && value <= max;
    return { min, max, value, valid };
  }
  const x = field("x", 0, size.width - 1);
  const y = field("y", 0, size.height - 1);
  const width = field("width", 1, size.width - (x.valid ? x.value : 0));
  const height = field("height", 1, size.height - (y.valid ? y.value : 0));
  return { x, y, width, height };
}

export function normalizedPixels(fields: Fields, size: Size): NormalizedRegion | null {
  const { x, y, width, height } = parse(fields, size);
  if (!x.valid || !y.valid || !width.valid || !height.valid) return null;
  return {
    x: x.value / size.width, y: y.value / size.height,
    width: width.value / size.width, height: height.value / size.height,
  };
}

export function RegionCoordinates({ fields, size, frozen, disabled, onChange }: {
  fields: Fields;
  size: Size;
  frozen: boolean;
  disabled: boolean;
  onChange: (fields: Fields) => void;
}) {
  const { t } = useCaptureI18n();
  const hint = React.useId();
  const parsed = parse(fields, size);
  return (
    <fieldset disabled={disabled} className="min-w-0 text-xs text-secondary">
      <legend className="sr-only">{t("capture.region.coordinates")}</legend>
      <p id={hint} className="my-1.5">{t(frozen ? "capture.portal.coordinates" : "capture.region.instructions", size)}</p>
      <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
        {keys.map(key => {
          const { min, max, valid } = parsed[key];
          const invalid = fields[key] !== undefined && !valid;
          const id = `${hint}-${key}`;
          return (
            <div key={key}>
              <label htmlFor={id}>{t(`capture.region.${key}`)}</label>
              <input id={id} type="text" inputMode="numeric" autoComplete="off" required
                value={fields[key] ?? ""} aria-invalid={invalid}
                aria-describedby={invalid ? `${id}-error ${hint}` : hint}
                onChange={event => onChange({ ...fields, [key]: event.target.value })}
                className="mt-1 w-full rounded-sm border border-default bg-canvas px-2 py-1 font-mono text-primary aria-invalid:border-danger-border focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring" />
              <div id={`${id}-error`} aria-live="polite" className="text-danger">
                {invalid && t("capture.region.range", { min, max })}
              </div>
            </div>
          );
        })}
      </div>
    </fieldset>
  );
}

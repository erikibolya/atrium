import type { ThemeTokens } from "../schema.js";

/** Geometry, type, spacing, layer and motion tokens shared by built-in themes. */
export type SharedGeometryTokens = Pick<
  ThemeTokens,
  "radius" | "typography" | "spacing" | "layers" | "motion"
>;

export const sharedGeometryTokens: SharedGeometryTokens = {
  radius: {
    "radius-sm": "3px",
    "radius-md": "6px",
    "radius-lg": "10px",
    "radius-full": "9999px",
  },
  typography: {
    "font-sans":
      '"Inter", "Segoe UI Variable", "Segoe UI", system-ui, -apple-system, sans-serif',
    "font-mono":
      '"JetBrains Mono", "Cascadia Code", "Cascadia Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
    "text-xs": "11px",
    "text-sm": "12px",
    "text-base": "13px",
    "text-lg": "15px",
  },
  spacing: {
    "space-0": "0px",
    "space-1": "4px",
    "space-2": "8px",
    "space-3": "12px",
    "space-4": "16px",
    "space-5": "20px",
    "space-6": "24px",
    "space-8": "32px",
    "space-10": "40px",
    "space-12": "48px",
  },
  layers: {
    "z-base": 0,
    "z-dropdown": 1000,
    "z-sticky": 1100,
    "z-overlay": 1200,
    "z-modal": 1300,
    "z-toast": 1400,
    "z-tooltip": 1500,
  },
  motion: {
    "motion-fast": "120ms",
    "motion-normal": "200ms",
    "motion-slow": "320ms",
    "motion-ease": "cubic-bezier(0.2, 0, 0, 1)",
    "motion-ease-emphasized": "cubic-bezier(0.2, 0.8, 0.2, 1)",
  },
};

/** Captures stay vivid in every theme so they remain legible on screenshots. */
export const annotationPalette = {
  "annotation-yellow": "#facc15",
  "annotation-orange": "#fb923c",
  "annotation-red": "#f43f5e",
  "annotation-pink": "#ec4899",
  "annotation-purple": "#a855f7",
  "annotation-blue": "#3b82f6",
  "annotation-teal": "#14b8a6",
  "annotation-green": "#22c55e",
} as const;

import type { Theme } from "../schema.js";
import { annotationPalette, sharedGeometryTokens } from "./shared.js";

/**
 * Atrium Brand — dark chrome with the corporate Atrium Teal accent
 * (seed #14B8A6, deep #0F766E) and branded selection/focus/active states.
 */
export const atriumBrandTheme: Theme = {
  schemaVersion: 1,
  id: "atrium-brand",
  name: "Atrium Brand",
  appearance: "dark",
  description:
    "Dark branded Atrium theme using the corporate Atrium Teal accent (seed #14B8A6 / deep #0F766E).",
  tokens: {
    surfaces: {
      "bg-window": "#0a1415",
      "bg-panel": "#0f1c1e",
      "bg-panel-raised": "#142628",
      "bg-input": "#0b181a",
      "bg-toolbar": "#0c191b",
      "bg-canvas": "#071011",
      "bg-overlay": "#162a2d",
      "bg-hover": "#173033",
      "bg-active": "#1d3f42",
      "bg-selected": "#0f766e",
      "bg-scrim": "rgba(0, 10, 12, 0.66)",
    },
    borders: {
      "border-subtle": "#1a3032",
      "border-default": "#244548",
      "border-strong": "#5c8f92",
      "focus-ring": "#5eead4",
    },
    text: {
      "text-primary": "#e7f5f2",
      "text-secondary": "#b7d2cd",
      "text-muted": "#8fb0aa",
      "text-disabled": "#5c7a75",
      "text-inverse": "#05201d",
      "text-link": "#2dd4bf",
    },
    brand: {
      brand: "#14b8a6",
      "brand-hover": "#2dd4bf",
      "brand-active": "#0d9488",
      "on-brand": "#04211e",
    },
    status: {
      success: "#34d399",
      "success-bg": "#0e2a22",
      "success-border": "#1e6b54",
      warning: "#fbbf24",
      "warning-bg": "#2a2210",
      "warning-border": "#8a6516",
      danger: "#f87171",
      "danger-bg": "#2c1519",
      "danger-border": "#8a3038",
      info: "#60a5fa",
      "info-bg": "#102233",
      "info-border": "#2a568c",
    },
    diff: {
      "diff-add": "#4ade80",
      "diff-add-bg": "#0d2a1e",
      "diff-remove": "#f87171",
      "diff-remove-bg": "#2c1619",
    },
    log: {
      "log-debug": "#94b0ab",
      "log-info": "#60a5fa",
      "log-warn": "#fbbf24",
      "log-error": "#f87171",
    },
    syntax: {
      "syntax-keyword": "#c792ea",
      "syntax-string": "#a5d6a7",
      "syntax-number": "#f78c6c",
      "syntax-comment": "#86a8a3",
      "syntax-function": "#61afef",
      "syntax-type": "#e5c07b",
      "syntax-variable": "#e06c75",
      "syntax-operator": "#5eead4",
      "syntax-punctuation": "#b9cfcb",
      "syntax-property": "#7dd3fc",
      "syntax-tag": "#ff9cac",
      "syntax-attribute": "#ffcb6b",
      "syntax-constant": "#d2a8ff",
    },
    nodes: {
      "node-bg": "#122729",
      "node-border": "#2d5558",
      "node-text": "#e7f5f2",
      "node-selected": "#2dd4bf",
      "node-running": "#60a5fa",
      "node-success": "#34d399",
      "node-warning": "#fbbf24",
      "node-danger": "#f87171",
    },
    annotations: { ...annotationPalette },
    ...sharedGeometryTokens,
    shadow: {
      "shadow-panel":
        "0 10px 28px rgba(0, 12, 14, 0.5), 0 1px 2px rgba(0, 12, 14, 0.4)",
      "shadow-modal":
        "0 24px 64px rgba(0, 12, 14, 0.6), 0 2px 6px rgba(0, 12, 14, 0.45)",
    },
  },
};

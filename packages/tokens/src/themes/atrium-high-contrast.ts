import type { Theme } from "../schema.js";
import { sharedGeometryTokens } from "./shared.js";

/**
 * High Contrast — accessibility theme for low-vision users. Pure black
 * surfaces, near-white text and vivid status/syntax colors designed to meet
 * AAA contrast for core text pairs.
 */
export const atriumHighContrastTheme: Theme = {
  schemaVersion: 1,
  id: "atrium-high-contrast",
  name: "High Contrast",
  appearance: "high-contrast",
  description:
    "Accessibility theme with pure black surfaces, white text, strong borders and high-visibility focus/status colors.",
  tokens: {
    surfaces: {
      "bg-window": "#000000",
      "bg-panel": "#000000",
      "bg-panel-raised": "#0a0a0a",
      "bg-input": "#000000",
      "bg-toolbar": "#000000",
      "bg-canvas": "#000000",
      "bg-overlay": "#000000",
      "bg-hover": "#1f1f1f",
      "bg-active": "#333333",
      "bg-selected": "#003d7a",
      "bg-scrim": "rgba(0, 0, 0, 0.85)",
    },
    borders: {
      "border-subtle": "#808080",
      "border-default": "#bfbfbf",
      "border-strong": "#ffffff",
      "focus-ring": "#ffe600",
    },
    text: {
      "text-primary": "#ffffff",
      "text-secondary": "#f2f2f2",
      "text-muted": "#d9d9d9",
      "text-disabled": "#8c8c8c",
      "text-inverse": "#000000",
      "text-link": "#7dd3fc",
    },
    brand: {
      brand: "#5eead4",
      "brand-hover": "#99f6e4",
      "brand-active": "#2dd4bf",
      "on-brand": "#000000",
    },
    status: {
      success: "#6ee7a0",
      "success-bg": "#002a12",
      "success-border": "#6ee7a0",
      warning: "#fde047",
      "warning-bg": "#2e2400",
      "warning-border": "#fde047",
      danger: "#ff9b9b",
      "danger-bg": "#3a0505",
      "danger-border": "#ff9b9b",
      info: "#8fd8ff",
      "info-bg": "#00203d",
      "info-border": "#8fd8ff",
    },
    diff: {
      "diff-add": "#7dfa9b",
      "diff-add-bg": "#003018",
      "diff-remove": "#ff9b9b",
      "diff-remove-bg": "#3a0505",
    },
    log: {
      "log-debug": "#e0e0e0",
      "log-info": "#8fd8ff",
      "log-warn": "#fde047",
      "log-error": "#ff9b9b",
    },
    syntax: {
      "syntax-keyword": "#ff9df5",
      "syntax-string": "#7dfa9b",
      "syntax-number": "#ffb86b",
      "syntax-comment": "#c2cede",
      "syntax-function": "#66d9ff",
      "syntax-type": "#ffe066",
      "syntax-variable": "#ff9b9b",
      "syntax-operator": "#5eead4",
      "syntax-punctuation": "#ffffff",
      "syntax-property": "#a5d8ff",
      "syntax-tag": "#ffa8d2",
      "syntax-attribute": "#ffd166",
      "syntax-constant": "#d9b8ff",
    },
    nodes: {
      "node-bg": "#000000",
      "node-border": "#ffffff",
      "node-text": "#ffffff",
      "node-selected": "#ffe600",
      "node-running": "#66d9ff",
      "node-success": "#7dfa9b",
      "node-warning": "#fde047",
      "node-danger": "#ff9b9b",
    },
    annotations: {
      "annotation-yellow": "#ffff00",
      "annotation-orange": "#ff9f0a",
      "annotation-red": "#ff5a52",
      "annotation-pink": "#ff7ac6",
      "annotation-purple": "#c59bff",
      "annotation-blue": "#66b3ff",
      "annotation-teal": "#40e0d0",
      "annotation-green": "#4ee36a",
    },
    ...sharedGeometryTokens,
    shadow: {
      "shadow-panel": "none",
      "shadow-modal": "none",
    },
  },
};

export const WINDOW_LABELS = ["hub", "studio", "capture", "brief"] as const;

export type WindowLabel = (typeof WINDOW_LABELS)[number];

export interface WindowMeta {
  label: WindowLabel;
  /** User-facing product name; `studio` is shown as Atrium Design. */
  productName: string;
  title: string;
  description: string;
}

export const WINDOW_META: Record<WindowLabel, WindowMeta> = {
  hub: {
    label: "hub",
    productName: "Atrium Hub",
    title: "Atrium",
    description: "Projects, board, tasks, runs, review and needs-attention in one shared snapshot.",
  },
  studio: {
    label: "studio",
    productName: "Atrium Design",
    title: "Atrium Design",
    description:
      "Human-only visual design review: briefs, rendered variants, sandboxed previews and decisions.",
  },
  capture: {
    label: "capture",
    productName: "Atrium Capture",
    title: "Atrium Capture",
    description:
      "Desktop screenshot and video capture, annotations, local offline drafts and upload status.",
  },
  brief: {
    label: "brief",
    productName: "Atrium Brief",
    title: "Atrium Brief",
    description: "Authoring workspace for briefs, flowcharts and dependency or machine graphs.",
  },
};

export function isWindowLabel(value: string): value is WindowLabel {
  return (WINDOW_LABELS as readonly string[]).includes(value);
}

/**
 * Resolves the window label from a Tauri/WebView URL. Accepts `?window=studio`
 * and `#studio` / `#window=studio`; `design` is an alias for the `studio`
 * window label. Unknown or missing values fall back to `hub`.
 */
export function resolveWindowLabel(search: string, hash = ""): WindowLabel {
  const params = new URLSearchParams(search);
  const hashValue = hash.replace(/^#\/?/, "");
  const hashCandidate = hashValue.includes("=") ? hashValue.split("=").pop() : hashValue;
  const candidates = [params.get("window"), hashCandidate];
  for (const candidate of candidates) {
    if (!candidate) continue;
    const normalized = candidate.trim().toLowerCase();
    if (normalized === "design") return "studio";
    if (isWindowLabel(normalized)) return normalized;
  }
  return "hub";
}

export function windowInitialSearch(label: WindowLabel): string {
  return label === "hub" ? "" : `?window=${label}`;
}

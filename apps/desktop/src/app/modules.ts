import {
  Activity,
  Camera,
  FileText,
  LayoutDashboard,
  PenTool,
  type LucideIcon,
} from "lucide-react";
import type { ModuleId } from "./mock-data";
import type { WindowLabel } from "./window";

export interface ModuleDefinition {
  id: ModuleId;
  label: string;
  productName: string;
  description: string;
  icon: LucideIcon;
  shortcut: string;
  windowLabel: WindowLabel | null;
  phase: string;
  capabilities: readonly string[];
}

export const MODULES: readonly ModuleDefinition[] = [
  {
    id: "hub",
    label: "Hub",
    productName: "Atrium Hub",
    description: "Projects, board, tasks, runs, review and needs-attention in one shared snapshot.",
    icon: LayoutDashboard,
    shortcut: "Ctrl 1",
    windowLabel: "hub",
    phase: "P6-03",
    capabilities: [
      "Projects with role-aware controls",
      "Board tabs whose counts match rendered cards",
      "Task detail with evidence, review and comments",
    ],
  },
  {
    id: "design",
    label: "Design",
    productName: "Atrium Design",
    description:
      "Human-only visual design review: briefs, rendered variants, sandboxed previews and decisions.",
    icon: PenTool,
    shortcut: "Ctrl 2",
    windowLabel: "studio",
    phase: "P6-04",
    capabilities: [
      "Variant strip with side-by-side compare",
      "Sandboxed previews with viewport controls",
      "Approve a variant to create an implementation task",
    ],
  },
  {
    id: "capture",
    label: "Capture",
    productName: "Atrium Capture",
    description:
      "Desktop screenshot and video capture, annotations, local offline drafts and upload status.",
    icon: Camera,
    shortcut: "Ctrl 3",
    windowLabel: "capture",
    phase: "P6-05",
    capabilities: [
      "Screenshot and region capture with annotations",
      "Offline drafts and retrying upload queue",
      "Extension pairing with a scoped PAT",
    ],
  },
  {
    id: "brief",
    label: "Brief",
    productName: "Atrium Brief",
    description: "Authoring workspace for briefs, flowcharts and dependency or machine graphs.",
    icon: FileText,
    shortcut: "Ctrl 4",
    windowLabel: "brief",
    phase: "P6-06",
    capabilities: [
      "Structured briefs with approvals",
      "Flowchart and dependency graph nodes",
      "Convert selected nodes into tasks and goals",
    ],
  },
  {
    id: "ops",
    label: "Ops",
    productName: "Atrium Ops",
    description: "Technical admin dashboard for services, workers, queues, logs and metrics.",
    icon: Activity,
    shortcut: "Ctrl 5",
    windowLabel: null,
    phase: "P7-02",
    capabilities: [
      "Service, worker and queue health snapshots",
      "Active and stuck run monitoring",
      "Token, session and alert administration",
    ],
  },
];

export function moduleForId(id: ModuleId): ModuleDefinition {
  return MODULES.find((module) => module.id === id) ?? MODULES[0]!;
}

export function moduleForWindowLabel(label: WindowLabel): ModuleDefinition {
  return MODULES.find((module) => module.windowLabel === label) ?? MODULES[0]!;
}

export function moduleForLabel(id: string): ModuleDefinition {
  return MODULES.find((module) => module.id === id) ?? MODULES[0]!;
}

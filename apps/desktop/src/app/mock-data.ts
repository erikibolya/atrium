export type ModuleId = "hub" | "design" | "capture" | "brief" | "ops";

export type BadgeTone = "neutral" | "brand" | "success" | "warning" | "danger" | "info" | "outline";

export type BoardColumnId = "queued" | "in_progress" | "review" | "done";

export interface MockRun {
  id: string;
  phase: string;
  progress: number;
  worker: string;
  elapsed: string;
}

export interface MockTask {
  id: string;
  title: string;
  role: string;
  priority: "High" | "Medium" | "Low";
  column: BoardColumnId;
  branch: string;
  proofCount: number;
  progress?: number;
  run?: MockRun;
  budgetPct: number;
  annotationTone: string;
  criteria: string[];
}

export interface BoardColumn {
  id: BoardColumnId;
  title: string;
  tone: "neutral" | "info" | "warning" | "success";
}

export const BOARD_COLUMNS: readonly BoardColumn[] = [
  { id: "queued", title: "Queued", tone: "neutral" },
  { id: "in_progress", title: "In progress", tone: "info" },
  { id: "review", title: "Review", tone: "warning" },
  { id: "done", title: "Done", tone: "success" },
];

export const MOCK_TASKS: readonly MockTask[] = [
  {
    id: "task-161",
    title: "Add retry guidance to failed run card",
    role: "Builder",
    priority: "Medium",
    column: "queued",
    branch: "feat/retry-guidance",
    proofCount: 1,
    budgetPct: 0,
    annotationTone: "bg-annotation-blue",
    criteria: [
      "Failed verify output is summarized in the card",
      "Retry guidance is visible without opening the task",
      "Retry counts are never fabricated client-side",
    ],
  },
  {
    id: "task-162",
    title: "Theme editor contrast warnings with exact ratios",
    role: "Builder",
    priority: "Low",
    column: "queued",
    branch: "feat/theme-contrast",
    proofCount: 0,
    budgetPct: 0,
    annotationTone: "bg-annotation-purple",
    criteria: [
      "Contrast warnings show the exact ratio",
      "Unknown token keys are rejected before save",
      "Custom themes extend a built-in base",
    ],
  },
  {
    id: "task-142",
    title: "Fix checkout button overlap at 1440px",
    role: "Builder",
    priority: "High",
    column: "in_progress",
    branch: "fix/checkout-overlap",
    proofCount: 2,
    progress: 62,
    run: {
      id: "1842",
      phase: "verify",
      progress: 62,
      worker: "wsl-worker-1",
      elapsed: "03:18",
    },
    budgetPct: 42,
    annotationTone: "bg-annotation-yellow",
    criteria: [
      "Button no longer overlaps the footer at 1440x900",
      "Existing 1280px layout remains unchanged",
      "Visual proof round is attached to the task",
    ],
  },
  {
    id: "task-137",
    title: "Capture upload queue backoff and offline drafts",
    role: "Builder",
    priority: "Medium",
    column: "in_progress",
    branch: "feat/capture-queue",
    proofCount: 1,
    progress: 28,
    run: {
      id: "1841",
      phase: "opencode",
      progress: 28,
      worker: "wsl-worker-2",
      elapsed: "07:44",
    },
    budgetPct: 24,
    annotationTone: "bg-annotation-teal",
    criteria: [
      "Drafts survive a side panel reopen",
      "Retry uses exponential backoff with jitter",
      "Revoked tokens stop uploads immediately",
    ],
  },
  {
    id: "task-128",
    title: "Review proof round for mobile navigation",
    role: "Reviewer",
    priority: "High",
    column: "review",
    branch: "feat/mobile-nav",
    proofCount: 3,
    budgetPct: 68,
    annotationTone: "bg-annotation-red",
    criteria: [
      "Original annotations compared with latest proof",
      "Reviewer feedback signature captured",
      "Approval never bypasses verify",
    ],
  },
  {
    id: "task-119",
    title: "Board tab counts match rendered cards",
    role: "Builder",
    priority: "Medium",
    column: "done",
    branch: "feat/board-counts",
    proofCount: 1,
    budgetPct: 100,
    annotationTone: "bg-annotation-green",
    criteria: [
      "Tab counts equal rendered cards",
      "Parent goals with active children stay in In progress",
      "Children never own board tabs",
    ],
  },
  {
    id: "task-115",
    title: "Session login with CSRF rotation",
    role: "Builder",
    priority: "High",
    column: "done",
    branch: "feat/auth-session",
    proofCount: 0,
    budgetPct: 100,
    annotationTone: "bg-annotation-orange",
    criteria: [
      "Session ID rotates on login",
      "Unsafe cookie requests require the CSRF header",
      "Tokens never reach localStorage",
    ],
  },
];

export interface MockRunRow {
  id: string;
  taskTitle: string;
  worker: string;
  phase: string;
  elapsed: string;
  status: "Running" | "Review" | "Succeeded" | "Failed";
  tone: BadgeTone;
}

export const MOCK_RUNS: readonly MockRunRow[] = [
  {
    id: "1842",
    taskTitle: "Fix checkout button overlap at 1440px",
    worker: "wsl-worker-1",
    phase: "verify",
    elapsed: "03:18",
    status: "Running",
    tone: "info",
  },
  {
    id: "1841",
    taskTitle: "Capture upload queue backoff and offline drafts",
    worker: "wsl-worker-2",
    phase: "opencode",
    elapsed: "07:44",
    status: "Running",
    tone: "info",
  },
  {
    id: "1840",
    taskTitle: "Review proof round for mobile navigation",
    worker: "wsl-worker-1",
    phase: "review",
    elapsed: "11:02",
    status: "Review",
    tone: "warning",
  },
  {
    id: "1839",
    taskTitle: "Board tab counts match rendered cards",
    worker: "wsl-worker-2",
    phase: "done",
    elapsed: "05:27",
    status: "Succeeded",
    tone: "success",
  },
];

export interface MockEvidence {
  id: string;
  title: string;
  kind: "Intake" | "Proof";
  meta: string;
  tone: string;
}

export const MOCK_EVIDENCE: readonly MockEvidence[] = [
  {
    id: "evidence-1",
    title: "Checkout footer overlap",
    kind: "Intake",
    meta: "1440x900 · 2 annotations",
    tone: "bg-annotation-yellow",
  },
  {
    id: "evidence-2",
    title: "Checkout fix proof",
    kind: "Proof",
    meta: "1440x900 · round 2",
    tone: "bg-annotation-green",
  },
  {
    id: "evidence-3",
    title: "Mobile navigation trace",
    kind: "Intake",
    meta: "390x844 · video 12s",
    tone: "bg-annotation-blue",
  },
];

export const MOCK_PROJECTS = ["Checkout Revamp", "Billing Portal", "Marketing Site"] as const;

export function priorityTone(priority: MockTask["priority"]): BadgeTone {
  switch (priority) {
    case "High":
      return "warning";
    case "Medium":
      return "info";
    case "Low":
      return "neutral";
  }
}

export function columnToneToBadge(tone: BoardColumn["tone"]): BadgeTone {
  switch (tone) {
    case "neutral":
      return "neutral";
    case "info":
      return "info";
    case "warning":
      return "warning";
    case "success":
      return "success";
  }
}

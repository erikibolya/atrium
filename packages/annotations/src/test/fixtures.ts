import type {
  Annotation,
  AnnotationStyle,
  ArrowAnnotation,
  CaptureDraft,
  EllipseAnnotation,
  FreehandAnnotation,
  PinAnnotation,
  RectangleAnnotation,
  VisualCapture,
  VisualRound,
} from "../types.js";

/** UUIDv7 fixtures aligned with docs/CONTRACTS.md §8 examples. */
export const IDS = {
  project: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
  user: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
  task: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03",
  run: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04",
  artifact: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10",
  traceArtifact: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11",
  capture: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30",
  round: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31",
  round2: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e32",
  annotation1: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e40",
  annotation2: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e41",
  annotation3: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e42",
  annotation4: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e43",
  annotation5: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44",
  draft: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e50",
} as const;

export const SHA = `sha256:${"a".repeat(64)}`;
export const TIMESTAMP = "2026-12-15T12:34:56.789Z";
export const PNG_DATA_URL = "data:image/png;base64,iVBORw0KGgo=";

export function validStyle(overrides: Partial<AnnotationStyle> = {}): AnnotationStyle {
  return { color: "#f43f5e", stroke_width: 0.003, opacity: 1, ...overrides };
}

export function rectangleAnnotation(
  overrides: Partial<RectangleAnnotation> = {},
): RectangleAnnotation {
  return {
    id: IDS.annotation1,
    type: "rectangle",
    x: 0.1,
    y: 0.2,
    width: 0.3,
    height: 0.25,
    style: validStyle(),
    note: "Button overlaps the footer",
    ...overrides,
  };
}

export function ellipseAnnotation(overrides: Partial<EllipseAnnotation> = {}): EllipseAnnotation {
  return {
    id: IDS.annotation2,
    type: "ellipse",
    x: 0.2,
    y: 0.3,
    width: 0.2,
    height: 0.1,
    style: validStyle({ color: "#14b8a6" }),
    ...overrides,
  };
}

export function arrowAnnotation(overrides: Partial<ArrowAnnotation> = {}): ArrowAnnotation {
  return {
    id: IDS.annotation3,
    type: "arrow",
    from: { x: 0.1, y: 0.1 },
    to: { x: 0.8, y: 0.7 },
    style: validStyle({ color: "#3b82f6" }),
    ...overrides,
  };
}

export function freehandAnnotation(
  overrides: Partial<FreehandAnnotation> = {},
): FreehandAnnotation {
  return {
    id: IDS.annotation4,
    type: "freehand",
    points: [
      { x: 0.1, y: 0.1 },
      { x: 0.2, y: 0.15 },
      { x: 0.3, y: 0.1 },
    ],
    closed: false,
    style: validStyle({ color: "#facc15" }),
    ...overrides,
  };
}

export function pinAnnotation(number = 1, overrides: Partial<PinAnnotation> = {}): PinAnnotation {
  return {
    id: number === 1 ? IDS.annotation5 : `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e${50 + number}`,
    type: "pin",
    x: 0.42,
    y: 0.33,
    number,
    style: validStyle({ color: "#f43f5e" }),
    ...overrides,
  };
}

export function validCapture(overrides: Record<string, unknown> = {}): VisualCapture {
  const base: VisualCapture = {
    schema_version: 1,
    id: IDS.capture,
    project_id: IDS.project,
    task_id: null,
    run_id: null,
    round_id: IDS.round,
    kind: "screenshot",
    source: "extension",
    created_at: TIMESTAMP,
    created_by: { kind: "user", id: IDS.user },
    url: "https://example.test/checkout",
    page_title: "Checkout",
    viewport: {
      width: 1440,
      height: 900,
      device_scale_factor: 1,
      scroll_x: 0,
      scroll_y: 0,
    },
    media: {
      artifact_id: IDS.artifact,
      sha256: SHA,
      mime: "image/png",
      size_bytes: 48213,
      width: 1440,
      height: 900,
      duration_ms: null,
      fps: null,
      frame_count: null,
    },
    annotations: [rectangleAnnotation()],
    trace_artifact_id: null,
    summary: "Optional plain-text summary (max 4000 chars).",
  };
  return { ...base, ...overrides } as VisualCapture;
}

export function validVideoCapture(overrides: Record<string, unknown> = {}): VisualCapture {
  return validCapture({
    kind: "video",
    media: {
      artifact_id: IDS.artifact,
      sha256: SHA,
      mime: "video/webm",
      size_bytes: 1234567,
      width: 1280,
      height: 720,
      duration_ms: 20000,
      fps: 30,
      frame_count: 600,
    },
    annotations: [
      rectangleAnnotation({ time: { start_ms: 12000, end_ms: 15500 } }),
      pinAnnotation(1, { id: IDS.annotation2, time: { at_ms: 12000 } }),
    ],
    ...overrides,
  });
}

export function validRound(overrides: Record<string, unknown> = {}): VisualRound {
  const base: VisualRound = {
    schema_version: 1,
    id: IDS.round,
    project_id: IDS.project,
    task_id: IDS.task,
    run_id: null,
    capture_id: IDS.capture,
    kind: "intake",
    round_number: 1,
    previous_round_id: null,
    created_at: TIMESTAMP,
    created_by: { kind: "user", id: IDS.user },
    summary: "Checkout button overlaps footer at 1440px.",
    artifacts: [
      { kind: "annotated_png", artifact_id: IDS.artifact, sha256: SHA },
    ],
  };
  return { ...base, ...overrides } as VisualRound;
}

export function validDraft(overrides: Record<string, unknown> = {}): CaptureDraft {
  const base: CaptureDraft = {
    schema_version: 1,
    draft_id: IDS.draft,
    created_at: TIMESTAMP,
    updated_at: TIMESTAMP,
    kind: "screenshot",
    source: "extension",
    project_id: null,
    task_id: null,
    url: "https://example.test/checkout",
    page_title: "Checkout",
    viewport: {
      width: 1440,
      height: 900,
      device_scale_factor: 1,
      scroll_x: 0,
      scroll_y: 0,
    },
    media: {
      mime: "image/png",
      size_bytes: 48213,
      width: 1440,
      height: 900,
    },
    annotations: [rectangleAnnotation()],
    summary: "",
    image_data_url: PNG_DATA_URL,
    upload_state: "local",
  };
  return { ...base, ...overrides } as CaptureDraft;
}

export function annotationsAllShapes(): Annotation[] {
  return [
    rectangleAnnotation(),
    ellipseAnnotation(),
    arrowAnnotation(),
    freehandAnnotation(),
    pinAnnotation(1),
  ];
}

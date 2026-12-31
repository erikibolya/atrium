/** Shared test fixtures/helpers (not a test file). */
import type { MessageResponse } from "../src/lib/messages.ts";
import type { Router } from "../src/lib/router.ts";
import type { CaptureDraft, Viewport } from "@atrium/annotations";

export const VALID_PAT = `atr_pat_${"A".repeat(43)}`;
export const OTHER_PAT = `atr_pat_${"B".repeat(43)}`;
export const BASE_TIME = "2026-12-15T12:34:56.789Z";
export const BASE_DATE = new Date(BASE_TIME);

export const IDS = {
  project: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
  user: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
  task: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03",
  capture: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30",
  round: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31",
  taskRound: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e34",
  draft: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e50",
  draft2: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e51",
} as const;

export const intakeSource = {
  project_id: IDS.project, capture_id: IDS.capture, round_id: IDS.round, account_id: IDS.user,
};

export function intakeResponse(title = "Fix overlap", captureId: string = IDS.capture, taskId: string = IDS.task) {
  const refs = { project_id: IDS.project, capture_id: captureId, task_id: taskId };
  return {
    task: { id: taskId, title, project_id: IDS.project, created_by: IDS.user, kind: "visual_task", status: "backlog" },
    round: { ...refs, schema_version: 1, id: IDS.taskRound, round_number: 1, previous_round_id: null,
      run_id: null, status: "submitted", kind: "intake" },
    link: { ...refs, kind: "created_task", round_id: IDS.taskRound, created_at: BASE_TIME },
  };
}

export function makePngBytes(width: number, height: number, extraBytes = 13): Uint8Array {
  const bytes = new Uint8Array(33 + extraBytes);
  bytes.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a], 0);
  bytes[8] = 0;
  bytes[9] = 0;
  bytes[10] = 0;
  bytes[11] = 13;
  bytes.set([0x49, 0x48, 0x44, 0x52], 12); // IHDR
  const view = new DataView(bytes.buffer);
  view.setUint32(16, width, false);
  view.setUint32(20, height, false);
  bytes[24] = 8; // bit depth
  bytes[25] = 6; // RGBA
  return bytes;
}

export function makePngDataUrl(width: number, height: number, extraBytes = 13): string {
  const bytes = makePngBytes(width, height, extraBytes);
  return `data:image/png;base64,${Buffer.from(bytes).toString("base64")}`;
}

export function validViewport(overrides: Partial<Viewport> = {}): Viewport {
  return {
    width: 1440,
    height: 900,
    device_scale_factor: 1,
    scroll_x: 0,
    scroll_y: 0,
    ...overrides,
  };
}

export const VALID_SCOPES = [
  "project:read",
  "task:read",
  "task:write",
  "events:read",
  "artifact:read",
  "capture:write",
];

export function validAuthMe(overrides: Record<string, unknown> = {}) {
  return {
    account: {
      id: IDS.user,
      email: "erik@atrium.test",
      display_name: "Erik Example",
      global_role: "owner",
      status: "active",
      revision: 1,
      created_at: BASE_TIME,
      updated_at: BASE_TIME,
    },
    principal: {
      kind: "pat",
      account_id: IDS.user,
      global_role: "owner",
      scopes: VALID_SCOPES,
      project_ids: [IDS.project],
      read_only: false,
      token_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e70",
    },
    available_projects: [
      { id: IDS.project, name: "Atrium", slug: "atrium", status: "active", role: "member" },
    ],
    server_time: BASE_TIME,
    ...overrides,
  };
}

export function makeDraft(overrides: Partial<CaptureDraft> = {}): CaptureDraft {
  return {
    schema_version: 1,
    draft_id: IDS.draft,
    created_at: BASE_TIME,
    updated_at: BASE_TIME,
    kind: "screenshot",
    source: "extension",
    project_id: null,
    task_id: null,
    url: "https://example.test/checkout",
    page_title: "Checkout",
    viewport: validViewport(),
    media: { mime: "image/png", size_bytes: makePngBytes(1440, 900).length, width: 1440, height: 900 },
    annotations: [],
    summary: "",
    image_data_url: makePngDataUrl(1440, 900),
    upload_state: "local",
    ...overrides,
  };
}

export function toArrayBuffer(bytes: Uint8Array): ArrayBuffer {
  const buffer = new ArrayBuffer(bytes.length);
  new Uint8Array(buffer).set(bytes);
  return buffer;
}

export type CallResult<T extends object> = MessageResponse<T>;

export async function call<T extends object>(
  router: Router,
  message: unknown,
): Promise<MessageResponse<T>> {
  return (await router.handleMessage(message)) as MessageResponse<T>;
}

export function expectOk<T extends object>(
  response: MessageResponse<T>,
): { ok: true } & T {
  if (!response.ok) {
    throw new Error(`Expected ok response, got ${response.error.code}: ${response.error.message}`);
  }
  return response;
}

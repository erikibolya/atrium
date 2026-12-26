import {
  bytesToBase64,
  createScreenshotDraft,
  createMemoryDraftStorage,
  type CaptureApi,
  type CaptureApiErrorPayload,
  type CaptureDraftStorage,
  type CaptureProvider,
  type CaptureReceipt,
  type CaptureRuntimeContext,
  type CaptureSnapshot,
  type CaptureTaskReceipt,
  type CaptureThumbnail,
  type CaptureThumbnailRequest,
  type CaptureUploadRequest,
  type CaptureUploadResult,
  type CaptureVideoResult,
  type DesktopCaptureDraft,
  type AttachCaptureInput,
  type CreateTaskFromCaptureInput,
} from "../src/modules/capture/index";
import { CaptureApiError } from "../src/modules/capture/index";

export const PROJECT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
export const PROJECT_ID_2 = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02";
export const TASK_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44";
export const TASK_ID_2 = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e45";
export const DRAFT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9d01";
export const DRAFT_ID_2 = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9d02";
export const CAPTURE_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30";
export const ROUND_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31";
export const ROUND_ID_2 = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e32";
export const FIXED_NOW = new Date("2026-12-16T10:00:00.000Z");

export const PNG_BYTES = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
export const PNG_BASE64 = bytesToBase64(PNG_BYTES);
export const PNG_DATA_URL = `data:image/png;base64,${PNG_BASE64}`;
export const TINY_WEBM_BYTES = new Uint8Array([0x1a, 0x45, 0xdf, 0xa3, 1, 2, 3, 4]);
export const TINY_WEBM_DATA_URL = `data:video/webm;base64,${bytesToBase64(TINY_WEBM_BYTES)}`;

export function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export function makeSnapshot(overrides: Partial<CaptureSnapshot> = {}): CaptureSnapshot {
  return {
    id: "snap-1",
    mode: "screen",
    source_id: "screen-1",
    source_name: "Display 1",
    mime: "image/png",
    width: 1280,
    height: 720,
    logical_width: 1280,
    logical_height: 720,
    scale_factor: 1,
    size_bytes: PNG_BYTES.length,
    image_data_url: PNG_DATA_URL,
    captured_at: "2026-12-16T10:00:00.000Z",
    ...overrides,
  };
}

export function makeThumbnail(overrides: Partial<CaptureThumbnail> = {}): CaptureThumbnail {
  return {
    source_id: "screen-1",
    source_name: "Display 1",
    kind: "screen",
    mime: "image/png",
    width: 320,
    height: 180,
    size_bytes: PNG_BYTES.length,
    image_data_url: PNG_DATA_URL,
    captured_at: "2026-12-16T10:00:00.000Z",
    ...overrides,
  };
}

export function makeDraft(overrides: Partial<DesktopCaptureDraft> = {}): DesktopCaptureDraft {
  const base = createScreenshotDraft(makeSnapshot(), {
    now: FIXED_NOW,
    draftId: DRAFT_ID,
    projectId: PROJECT_ID,
    taskId: null,
  });
  return {
    ...clone(base),
    ...clone(overrides),
  };
}

export function makeRuntime(
  overrides: Partial<CaptureRuntimeContext> = {},
): CaptureRuntimeContext {
  return {
    authStatus: "authenticated",
    connection: "online",
    profileId: "profile-1",
    profileName: "Work",
    serverUrl: "https://atrium.example.test",
    keyring: "os_keyring",
    projects: [{ id: PROJECT_ID, name: "Checkout Revamp", slug: "checkout" }],
    activeProjectId: PROJECT_ID,
    ...overrides,
  };
}

export interface FakeProviderOptions {
  screenshots?: boolean;
  regions?: boolean;
  windows?: boolean;
  videoAvailable?: boolean;
  sources?: Awaited<ReturnType<CaptureProvider["listSources"]>>;
  capabilitiesError?: CaptureApiError;
  sourcesError?: CaptureApiError;
  snapshotError?: CaptureApiError;
  snapshot?: Partial<CaptureSnapshot>;
  thumbnail?:
    | Partial<CaptureThumbnail>
    | ((
        request: CaptureThumbnailRequest,
        callIndex: number,
        sourceCallIndex: number,
      ) => Partial<CaptureThumbnail> | Promise<Partial<CaptureThumbnail>>);
  thumbnailError?:
    | CaptureApiError
    | ((request: CaptureThumbnailRequest, callIndex: number, sourceCallIndex: number) => CaptureApiError | null);
  videoResult?: Partial<CaptureVideoResult>;
  videoError?: CaptureApiError;
}

export interface FakeProvider extends CaptureProvider {
  calls: {
    capabilities: number;
    listSources: number;
    captureSnapshot: Parameters<CaptureProvider["captureSnapshot"]>[0][];
    captureThumbnail: Parameters<CaptureProvider["captureThumbnail"]>[0][];
    startVideo: Parameters<CaptureProvider["startVideo"]>[0][];
    stopVideo: number;
    cancelVideo: number;
  };
}

export function createFakeProvider(options: FakeProviderOptions = {}): FakeProvider {
  const calls: FakeProvider["calls"] = {
    capabilities: 0,
    listSources: 0,
    captureSnapshot: [],
    captureThumbnail: [],
    startVideo: [],
    stopVideo: 0,
    cancelVideo: 0,
  };
  const videoAvailable = options.videoAvailable ?? true;
  const screenshots = options.screenshots ?? true;
  const sources = options.sources ?? [
    {
      id: "screen-1",
      kind: "screen" as const,
      title: "Display 1",
      bounds: { x: 0, y: 0, width: 1280, height: 720 },
      scale_factor: 1,
      primary: true,
      preview_data_url: PNG_DATA_URL,
    },
    {
      id: "window-7",
      kind: "window" as const,
      title: "Checkout — Browser",
      bounds: { x: 10, y: 20, width: 900, height: 700 },
      scale_factor: 1,
      primary: false,
      preview_data_url: null,
    },
  ];
  return {
    calls,
    async capabilities() {
      calls.capabilities += 1;
      if (options.capabilitiesError) throw options.capabilitiesError;
      return {
        screenshots,
        regions: options.regions ?? screenshots,
        windows: options.windows ?? screenshots,
        video: {
          available: videoAvailable,
          max_duration_ms: 120000,
          max_width: 1920,
          max_height: 1080,
          max_fps: 30,
          max_bytes: 500 * 1024 * 1024,
        },
        backend: "fake",
        platform: "test",
        unavailable_reason: screenshots ? null : "capture_backend_unavailable",
      };
    },
    async listSources() {
      calls.listSources += 1;
      if (options.sourcesError) throw options.sourcesError;
      return clone(sources);
    },
    async captureSnapshot(request) {
      calls.captureSnapshot.push(request);
      if (options.snapshotError) throw options.snapshotError;
      return makeSnapshot({
        mode: request.mode,
        source_id: request.source_id ?? null,
        source_name:
          sources.find((source) => source.id === request.source_id)?.title ?? "Display 1",
        ...(options.snapshot ?? {}),
      });
    },
    async captureThumbnail(request) {
      calls.captureThumbnail.push(clone(request));
      const callIndex = calls.captureThumbnail.length;
      const sourceCallIndex = calls.captureThumbnail.filter(
        (call) => call.source_id === request.source_id,
      ).length;
      const error =
        typeof options.thumbnailError === "function"
          ? options.thumbnailError(request, callIndex, sourceCallIndex)
          : options.thumbnailError;
      if (error) throw error;
      const source = sources.find((item) => item.id === request.source_id);
      const override =
        typeof options.thumbnail === "function"
          ? await options.thumbnail(request, callIndex, sourceCallIndex)
          : options.thumbnail;
      return makeThumbnail({
        source_id: request.source_id,
        source_name: source?.title ?? "Display 1",
        kind: source?.kind ?? "screen",
        ...(override ?? {}),
      });
    },
    async startVideo(request) {
      calls.startVideo.push(request);
      if (options.videoError) throw options.videoError;
      return crypto.randomUUID();
    },
    async stopVideo() {
      calls.stopVideo += 1;
      if (options.videoError) throw options.videoError;
      return {
        mime: "video/webm",
        width: 1280,
        height: 720,
        duration_ms: 1500,
        fps: 30,
        frame_count: 45,
        size_bytes: TINY_WEBM_BYTES.length,
        media_data_url: TINY_WEBM_DATA_URL,
        ...(options.videoResult ?? {}),
      };
    },
    async cancelVideo() {
      calls.cancelVideo += 1;
    },
  };
}

export interface FakeApiCalls {
  upload: CaptureUploadRequest[];
  createTask: Array<{
    capture_id: string;
    idempotency_key: string;
    request: CreateTaskFromCaptureInput;
  }>;
  attach: Array<{
    capture_id: string;
    idempotency_key: string;
    request: AttachCaptureInput;
  }>;
}

export interface FakeApiOptions {
  upload?: (request: CaptureUploadRequest) => Promise<CaptureUploadResult>;
  createTask?: (input: {
    capture_id: string;
    idempotency_key: string;
    request: CreateTaskFromCaptureInput;
  }) => Promise<CaptureTaskReceipt>;
  attach?: (input: {
    capture_id: string;
    idempotency_key: string;
    request: AttachCaptureInput;
  }) => Promise<CaptureTaskReceipt>;
}

export interface FakeApi extends CaptureApi {
  calls: FakeApiCalls;
}

export function defaultReceipt(overrides: Partial<CaptureReceipt> = {}): CaptureReceipt {
  return {
    capture_id: CAPTURE_ID,
    round_id: ROUND_ID,
    round_number: 1,
    submitted_at: "2026-12-16T10:00:05.000Z",
    ...overrides,
  };
}

export function createFakeApi(options: FakeApiOptions = {}): FakeApi {
  const calls: FakeApiCalls = { upload: [], createTask: [], attach: [] };
  return {
    calls,
    async uploadCapture(request) {
      calls.upload.push(clone(request));
      if (options.upload) return options.upload(request);
      return { receipt: defaultReceipt() };
    },
    async createTaskFromCapture(input) {
      calls.createTask.push(clone(input));
      if (options.createTask) return options.createTask(input);
      return {
        capture_id: input.capture_id,
        task_id: TASK_ID,
        task_title: input.request.title,
        round_id: ROUND_ID_2,
        link_kind: "created_task",
      };
    },
    async attachCapture(input) {
      calls.attach.push(clone(input));
      if (options.attach) return options.attach(input);
      return {
        capture_id: input.capture_id,
        task_id: input.request.task_id,
        task_title: "Existing task",
        round_id: ROUND_ID_2,
        link_kind: "attached",
      };
    },
  };
}

export function createFakeStorage(initial: DesktopCaptureDraft[] = []): CaptureDraftStorage & {
  snapshot(): DesktopCaptureDraft[];
} {
  return createMemoryDraftStorage(initial);
}

export function errorPayload(
  status: number,
  code: string,
  overrides: Partial<CaptureApiErrorPayload> = {},
): CaptureApiErrorPayload {
  return {
    status,
    code,
    message: `Test error ${code}`,
    retryable: status === 429 || status >= 500,
    request_id: "req-test-1",
    ...overrides,
  };
}

export function apiError(
  status: number,
  code: string,
  overrides: Partial<CaptureApiErrorPayload> = {},
): CaptureApiError {
  return new CaptureApiError(errorPayload(status, code, overrides));
}

export function mockRect(
  element: Element,
  rect: { left?: number; top?: number; width: number; height: number },
): void {
  const left = rect.left ?? 0;
  const top = rect.top ?? 0;
  const value = {
    x: left,
    y: top,
    left,
    top,
    width: rect.width,
    height: rect.height,
    right: left + rect.width,
    bottom: top + rect.height,
    toJSON: () => ({}),
  } as DOMRect;
  Object.defineProperty(element, "getBoundingClientRect", {
    configurable: true,
    value: () => value,
  });
}

/**
 * Capture provider adapters: real Tauri Rust commands (`capture_*`) and a fail-closed
 * unavailable provider for preview/non-Tauri hosts. Tests inject their own fake provider.
 */
import { isUuid } from "../../lib/auth/validation";
import { CaptureApiError, toCaptureApiError } from "./errors";
import type { CaptureInvoke } from "./storage";
import type {
  CaptureCapabilities,
  CaptureDisplaySource,
  CaptureProvider,
  CaptureSnapshot,
  CaptureSnapshotRequest,
  CaptureThumbnail,
  CaptureThumbnailRequest,
  CaptureVideoResult,
  CaptureVideoSession,
  CaptureVideoStartRequest,
  HotkeyStatus,
} from "./types";

export const UNAVAILABLE_VIDEO_CAPS = {
  available: false,
  max_duration_ms: 0,
  max_width: 0,
  max_height: 0,
  max_fps: 0,
  max_bytes: 0,
} as const;

function unavailableProvider(reason: string): CaptureProvider {
  const error = () =>
    new CaptureApiError({
      code: "capture_backend_unavailable",
      message: "Screen capture is unavailable on this build.",
      status: null,
      retryable: false,
    });
  const videoError = () =>
    new CaptureApiError({
      code: "video_capture_unavailable",
      message: "Video recording is unavailable on this build.",
      status: null,
      retryable: false,
    });
  return {
    async capabilities(): Promise<CaptureCapabilities> {
      return {
        screenshots: false,
        regions: false,
        windows: false,
        video: { ...UNAVAILABLE_VIDEO_CAPS },
        backend: "unavailable",
        platform: "unknown",
        unavailable_reason: reason,
      };
    },
    async listSources(): Promise<CaptureDisplaySource[]> {
      return [];
    },
    async captureSnapshot(_request: CaptureSnapshotRequest): Promise<CaptureSnapshot> {
      throw error();
    },
    async captureThumbnail(_request: CaptureThumbnailRequest): Promise<CaptureThumbnail> {
      throw error();
    },
    async startVideo(_request: CaptureVideoStartRequest): Promise<CaptureVideoSession> {
      throw videoError();
    },
    async stopVideo(): Promise<CaptureVideoResult> {
      throw videoError();
    },
    async cancelVideo(): Promise<void> {
      throw videoError();
    },
  };
}

/** Fail-closed provider used when no Tauri capture backend is available. */
export function createUnavailableCaptureProvider(
  reason = "capture_backend_unavailable",
): CaptureProvider {
  return unavailableProvider(reason);
}

/** The desktop portal advertises source types until the user grants access. */
export function usesPortal(caps: CaptureCapabilities | null): boolean {
  return caps?.backend === "xdg-desktop-portal";
}

export function usesWindowsVideoPicker(caps: CaptureCapabilities | null): boolean {
  return caps?.video.available === true && caps.video.source_picker === "windows";
}

export const CAPTURE_HOTKEY = "Ctrl+Shift+4";

/** Tauri Rust-backed capture provider. */
export function createTauriCaptureProvider(invoke: CaptureInvoke): CaptureProvider {
  let capturePageId: string | null = null;
  const invalidRecording = () => new CaptureApiError({
    code: "invalid_capture",
    message: "Invalid recording response.",
  });
  const call = async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    try {
      return (await invoke(command, args)) as T;
    } catch (error) {
      throw toCaptureApiError(error);
    }
  };
  return {
    hotkey: {
      status: () => call<HotkeyStatus>("capture_hotkey_status"),
      register: () => call<HotkeyStatus>("capture_hotkey_register", { accelerator: CAPTURE_HOTKEY }),
      unregister: () => call<HotkeyStatus>("capture_hotkey_unregister"),
    },
    async capabilities() {
      const { capture_page_id, ...caps } = await call<CaptureCapabilities & { capture_page_id?: unknown }>(
        "capture_capabilities",
      );
      capturePageId = isUuid(capture_page_id) ? capture_page_id : null;
      return caps;
    },
    listSources() {
      return call<CaptureDisplaySource[]>("capture_list_sources");
    },
    captureSnapshot(request: CaptureSnapshotRequest) {
      return call<CaptureSnapshot>("capture_snapshot", {
        request: {
          mode: request.mode,
          source_id: request.source_id ?? null,
          region: request.region ?? null,
        },
      });
    },
    captureThumbnail(request: CaptureThumbnailRequest) {
      return call<CaptureThumbnail>("capture_thumbnail", {
        request: {
          source_id: request.source_id,
        },
      });
    },
    async startVideo(request: CaptureVideoStartRequest) {
      const status = await call<{ recording: boolean; recording_id: unknown; remaining_ms?: unknown }>("capture_video_start", {
        ...(capturePageId && { capturePageId }),
        request: {
          source_id: request.source_id,
          consent: request.consent,
          max_duration_ms: request.max_duration_ms ?? null,
          width: request.width ?? null,
          height: request.height ?? null,
          fps: request.fps ?? null,
        },
      });
      if (status?.recording !== true || !isUuid(status.recording_id)) throw invalidRecording();
      // Timing is advisory. Retain the confirmed session ID for Stop/Cancel
      // even when an older host omits the clock or reports an invalid value.
      const left = status.remaining_ms;
      return {
        recordingId: status.recording_id,
        remainingMs: typeof left === "number" && Number.isSafeInteger(left) && left >= 0 &&
          left <= (request.max_duration_ms ?? 120_000) ? left : null,
      };
    },
    async videoFinished(recordingId) {
      return (await call<unknown>("capture_video_finished", { recordingId })) === true;
    },
    async stopVideo(recordingId) {
      const video = await call<CaptureVideoResult>("capture_video_stop", { recordingId });
      if (typeof video?.media_data_url !== "string") throw invalidRecording();
      return video;
    },
    async cancelVideo(recordingId, options) {
      const status = await call<{ recording: boolean; recording_id: unknown }>("capture_video_cancel",
        options?.abandon ? { recordingId, abandon: true } : { recordingId });
      if (status?.recording !== false || status.recording_id !== null) throw invalidRecording();
    },
  };
}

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
  CaptureVideoStartRequest,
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
    async startVideo(_request: CaptureVideoStartRequest): Promise<string> {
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

/** Tauri Rust-backed capture provider. */
export function createTauriCaptureProvider(invoke: CaptureInvoke): CaptureProvider {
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
    capabilities() {
      return call<CaptureCapabilities>("capture_capabilities");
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
      const status = await call<{ recording: boolean; recording_id: unknown }>("capture_video_start", {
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
      return status.recording_id;
    },
    async videoFinished(recordingId) {
      return (await call<unknown>("capture_video_finished", { recordingId })) === true;
    },
    async stopVideo(recordingId) {
      const video = await call<CaptureVideoResult>("capture_video_stop", { recordingId });
      if (typeof video?.media_data_url !== "string") throw invalidRecording();
      return video;
    },
    async cancelVideo(recordingId) {
      const status = await call<{ recording: boolean; recording_id: unknown }>("capture_video_cancel", { recordingId });
      if (status?.recording !== false || status.recording_id !== null) throw invalidRecording();
    },
  };
}

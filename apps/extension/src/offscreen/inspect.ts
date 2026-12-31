import { isUuidV7 } from "@atrium/annotations";
import { IndexedDbRecordingMediaStore, type FrameGap, type RecordingMediaStore } from "../lib/recording-drafts.ts";
import type { RecordingConfig, RecordingResult } from "./recorder-core.ts";
import { webmTiming } from "./webm-end.ts";

type Frame = { width: number; height: number; playback_ms: number | null };
type InspectedMedia = Frame & { media_revision: string; frame_gap?: FrameGap };

// tabCapture can report nominal input bounds before the capture settles.
// Measure a playable frame from the file actually written by the worker.
function decodeFirstFrame(video: HTMLVideoElement, blob: Blob, config: RecordingConfig, signal: AbortSignal) {
  return new Promise<Frame>((resolve, reject) => {
    const url = URL.createObjectURL(blob);
    let first: Frame | undefined;
    let finished = false;
    function finish(frame?: Frame) {
      if (finished) return;
      finished = true;
      signal.removeEventListener("abort", fail);
      video.removeEventListener("error", fail);
      video.removeEventListener("loadedmetadata", check);
      video.removeEventListener("resize", check);
      video.removeEventListener("loadeddata", ready);
      try {
        video.pause();
        video.removeAttribute("src");
        video.load();
      } finally {
        URL.revokeObjectURL(url);
        if (frame) resolve(frame);
        else reject(new Error("Recording could not be decoded."));
      }
    }
    function fail() { finish(); }
    function check() {
      const { videoWidth: width, videoHeight: height, duration } = video;
      if (video.src !== url || (video.currentSrc && video.currentSrc !== url) ||
          !Number.isInteger(width) || width < 1 || width > config.maxWidth ||
          !Number.isInteger(height) || height < 1 || height > config.maxHeight ||
          (first && (first.width !== width || first.height !== height)) ||
          // A streaming WebM may have no duration in its header.
          (duration !== Infinity && (!Number.isFinite(duration) || duration <= 0 ||
            duration * 1000 > config.maxDurationMs))) {
        return fail();
      }
      // Check the unrounded duration against the cap before converting to
      // the integer millisecond clock used for annotations.
      first = { width, height, playback_ms: duration === Infinity ? null : Math.max(1, Math.round(duration * 1000)) };
    }
    function ready() {
      check();
      finish(video.readyState >= 2 ? first : undefined);
    }
    signal.addEventListener("abort", fail, { once: true });
    video.addEventListener("error", fail);
    video.addEventListener("loadedmetadata", check);
    video.addEventListener("resize", check);
    video.addEventListener("loadeddata", ready);
    try {
      video.muted = true;
      video.preload = "auto";
      video.src = url;
      video.load();
    } catch { fail(); }
  });
}

/** Read only the active recording. No Blob or decoder URL crosses Chrome's JSON channel. */
export async function inspectRecording(
  result: RecordingResult,
  config: RecordingConfig,
  signal: AbortSignal,
  store: Pick<RecordingMediaStore, "revision" | "get"> = new IndexedDbRecordingMediaStore(),
  createVideo = () => document.createElement("video"),
): Promise<InspectedMedia> {
  signal.throwIfAborted();
  const controller = new AbortController();
  const abort = () => controller.abort();
  signal.addEventListener("abort", abort, { once: true });
  const deadline = setTimeout(abort, 10_000);
  const inspect = async () => {
    const id = result.recording_id;
    const revision = await store.revision(id);
    controller.signal.throwIfAborted();
    if (!isUuidV7(revision)) throw new Error("Missing recording revision.");
    const blob = await store.get(id);
    controller.signal.throwIfAborted();
    if (!blob?.size || blob.size !== result.size_bytes || blob.size > config.maxSizeBytes ||
        blob.type !== result.mime) throw new Error("Recording data does not match.");
    const measured = await decodeFirstFrame(createVideo(), blob, config, controller.signal);
    let gap: FrameGap | undefined;
    if (measured.playback_ms === null && result.mime === "video/webm") {
      // Streaming WebM has no finite duration at loadeddata. A lone frame
      // at zero proves no positive span; never invent its duration.
      const timing = await webmTiming(blob, controller.signal);
      if (timing && timing.last_ms > config.maxDurationMs) throw new Error("Recording exceeds the duration cap.");
      measured.playback_ms = timing?.last_ms || null;
      gap = timing?.frame_gap;
    }
    controller.signal.throwIfAborted();
    if (await store.revision(id) !== revision) throw new Error("Recording changed during inspection.");
    return { ...measured, media_revision: revision, ...(gap && { frame_gap: gap }) };
  };
  try {
    const interrupted = new Promise<never>((_, reject) => {
      controller.signal.addEventListener("abort", () => reject(new Error("Recording inspection stopped.")), { once: true });
    });
    return await Promise.race([inspect(), interrupted]);
  } finally {
    clearTimeout(deadline);
    signal.removeEventListener("abort", abort);
  }
}

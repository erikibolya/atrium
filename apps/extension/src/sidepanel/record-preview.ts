import { clampTimecode } from "@atrium/annotations";
import {
  IndexedDbRecordingMediaStore,
  dataUrlToBlob,
  type RecordingDraft,
} from "../lib/recording-drafts.ts";

type PreviewState = "empty" | "loading" | "ready" | "omitted" | "missing" | "failed" | "blocked";

/** One local media source per panel. Storage notifications for notes must not restart playback. */
export function bindRecordingPreview(video: HTMLVideoElement, changed: () => void, beforeRevoke?: () => void) {
  const store = new IndexedDbRecordingMediaStore();
  let source: RecordingDraft | null = null;
  let url: string | null = null;
  let state: PreviewState = "empty";
  let hasMedia = false;
  let closed = false;
  let playRequest = 0;

  function detach(): void {
    ++playRequest;
    video.hidden = true;
    if (!url) return;
    const previous = url;
    url = null;
    try {
      beforeRevoke?.();
      video.pause();
      video.removeAttribute("src");
      video.load();
    } finally {
      URL.revokeObjectURL(previous);
    }
  }

  function unavailable(reason: "missing" | "failed"): void {
    state = reason;
    detach();
    changed();
  }

  async function load(draft: RecordingDraft): Promise<void> {
    try {
      // Only a missing local file is recoverable by restoring the media. A
      // wrong container or size needs a separate integrity error in the UI.
      const blob = draft.media_data_url !== undefined
        ? dataUrlToBlob(draft.media_data_url) : await store.get(draft.draft_id);
      if (source !== draft) return;
      if (!blob) return unavailable("missing");
      if (!blob.size || blob.size !== draft.media.size_bytes || blob.type.split(";")[0] !== draft.media.mime) {
        return unavailable("failed");
      }
      // Local decoding support is independent of the server's upload checks.
      hasMedia = true;
      url = URL.createObjectURL(blob);
      video.src = url;
    } catch {
      if (source === draft) unavailable("failed");
    }
  }

  function select(draft: RecordingDraft | null): void {
    if (closed) return;
    if (draft && source && draft.draft_id === source.draft_id &&
        draft.media_data_url === source.media_data_url && draft.media_omitted === source.media_omitted &&
        draft.media.size_bytes === source.media.size_bytes && draft.media.mime === source.media.mime &&
        draft.media.duration_ms === source.media.duration_ms) return;
    hasMedia = false;
    detach();
    // Unique per load, including an A → B → A switch before the first read finishes.
    source = draft ? { ...draft } : null;
    state = !source ? "empty" : source.media_omitted ? "omitted" : "loading";
    if (source && state === "loading") void load(source);
  }

  const ready = () => state === "ready" || state === "blocked";
  const playing = () => ready() && !video.paused && !video.ended;
  function position(): number {
    return source && ready() ? clampTimecode(Math.round(video.currentTime * 1000), source.media.duration_ms) : 0;
  }

  video.addEventListener("loadedmetadata", () => {
    if (!url || state !== "loading") return;
    state = "ready";
    video.hidden = false;
    changed();
  });
  video.addEventListener("error", () => {
    if (url) unavailable("failed");
  });
  for (const event of ["play", "pause", "ended", "timeupdate", "seeking", "seeked"]) {
    video.addEventListener(event, () => {
      if (!ready()) return;
      if (event === "play") state = "ready";
      changed();
    });
  }

  function seek(ms: number): void {
    if (!source || !ready()) return;
    ++playRequest;
    video.pause();
    try {
      video.currentTime = clampTimecode(ms, source.media.duration_ms) / 1000;
      changed();
    } catch {
      unavailable("failed");
    }
  }

  async function toggle(): Promise<void> {
    if (!ready()) return;
    const request = ++playRequest;
    if (playing()) {
      video.pause();
      changed();
      return;
    }
    try {
      if (video.ended || video.currentTime >= video.duration) video.currentTime = 0;
      await video.play();
    } catch {
      if (request !== playRequest) return;
      state = "blocked";
      video.pause();
      changed();
    }
  }

  function close(): void {
    select(null);
    closed = true;
  }
  return {
    select, close, toggle, seek, ready, playing, position,
    get state() { return state; },
    get hasMedia() { return hasMedia; },
  };
}

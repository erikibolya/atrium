import { clampTimecode } from "@atrium/annotations";
import {
  IndexedDbRecordingMediaStore,
  dataUrlToBlob,
  readStoredRecording,
  type RecordingDraft,
} from "../lib/recording-drafts.ts";

type PreviewState = "empty" | "loading" | "ready" | "omitted" | "missing" | "failed" | "blocked" | "mismatch";

export function matchesVideo(video: HTMLVideoElement, url: string, media: RecordingDraft["media"]): boolean {
  const { videoWidth, videoHeight } = video;
  return video.src === url && video.currentSrc === url && !video.srcObject &&
    Number.isInteger(videoWidth) && videoWidth > 0 && videoWidth === media.width &&
    Number.isInteger(videoHeight) && videoHeight > 0 && videoHeight === media.height;
}

/** One local media source per panel. Storage notifications for notes must not restart playback. */
export function bindRecordingPreview(video: HTMLVideoElement, changed: () => void, beforeRevoke?: () => void) {
  const store = new IndexedDbRecordingMediaStore();
  let source: RecordingDraft | null = null;
  let url: string | null = null;
  let state: PreviewState = "empty";
  let hasMedia = false;
  let closed = false;
  let playRequest = 0;
  let deadline: ReturnType<typeof setTimeout> | undefined;
  let revision: string | null | undefined;

  function detach(): void {
    ++playRequest;
    clearTimeout(deadline);
    video.hidden = true;
    if (!url) return;
    const previous = url;
    url = null;
    try {
      beforeRevoke?.();
      video.pause();
      if (video.srcObject) video.srcObject = null;
      video.removeAttribute("src");
      video.load();
    } finally {
      URL.revokeObjectURL(previous);
    }
  }

  function unavailable(reason: "missing" | "failed" | "mismatch"): void {
    if (reason === "mismatch") hasMedia = false;
    state = reason;
    detach();
    changed();
  }

  async function load(draft: RecordingDraft): Promise<void> {
    try {
      // Only a missing local file is recoverable by restoring the media. A
      // wrong container or size needs a separate integrity error in the UI.
      let blob: Blob | null;
      if (draft.media_data_url !== undefined) {
        if (draft.media_revision !== undefined) return unavailable("mismatch");
        blob = dataUrlToBlob(draft.media_data_url);
      } else {
        const stored = await readStoredRecording(draft, store);
        if (source !== draft) return;
        if (!stored) return unavailable("mismatch");
        revision = stored.revision;
        blob = stored.blob;
      }
      if (source !== draft) return;
      if (!blob) return unavailable("missing");
      if (!blob.size || blob.size !== draft.media.size_bytes || blob.type.split(";")[0] !== draft.media.mime) {
        return unavailable("failed");
      }
      // Local decoding support is independent of the server's upload checks.
      hasMedia = true;
      url = URL.createObjectURL(blob);
      deadline = setTimeout(() => {
        if (source === draft && state === "loading") decodeFailed();
      }, 12_000);
      video.src = url;
    } catch {
      if (source === draft) unavailable("failed");
    }
  }

  function selected(draft: RecordingDraft): boolean {
    return source !== null && draft.draft_id === source.draft_id &&
      draft.media_revision === source.media_revision &&
      draft.media_data_url === source.media_data_url && draft.media_omitted === source.media_omitted &&
      draft.media.size_bytes === source.media.size_bytes && draft.media.mime === source.media.mime &&
      draft.media.width === source.media.width && draft.media.height === source.media.height &&
      draft.media.fps === source.media.fps && draft.media.frame_count === source.media.frame_count &&
      draft.media.duration_ms === source.media.duration_ms;
  }

  // Notes can change without replacing the blob. A replacement can also keep
  // the exact same ID, dimensions and byte length.
  async function currentRevision(draft: RecordingDraft): Promise<boolean> {
    if (revision === undefined) return source === draft;
    try {
      const current = await store.revision(draft.draft_id);
      if (source !== draft) return false;
      if (current === revision) return true;
      if (draft.media_revision !== undefined) {
        revision = undefined;
        unavailable("mismatch");
        return false;
      }
      select(null);
      select(draft);
      changed();
    } catch {
      if (source === draft) unavailable("mismatch");
    }
    return false;
  }

  function select(draft: RecordingDraft | null): void {
    if (closed) return;
    if (draft && selected(draft)) {
      if (url && wrongSource()) mismatch();
      else if (source && revision !== undefined) void currentRevision(source);
      return;
    }
    revision = undefined;
    hasMedia = false;
    detach();
    // Unique per load, including an A → B → A switch before the first read finishes.
    source = draft ? { ...draft, media: { ...draft.media } } : null;
    state = !source ? "empty" : source.media_omitted ? "omitted" : "loading";
    if (source && state === "loading") void load(source);
  }

  // Inline media came from an untrusted offline bundle. Chromium may report
  // Infinity for streaming WebM and publish the finite duration later.
  function durationMatches(draft: RecordingDraft): boolean {
    if (draft.media_data_url === undefined || !Number.isFinite(video.duration)) return true;
    return video.duration > 0 && Math.abs(video.duration * 1000 - draft.media.duration_ms) <= 1;
  }
  const ready = () => (state === "ready" || state === "blocked") &&
    !!source && !!url && matchesVideo(video, url, source.media) && durationMatches(source);
  const uploadable = () => hasMedia && (state === "failed" || ready());
  const playing = () => ready() && !video.paused && !video.ended;
  function position(): number {
    return source && ready() ? clampTimecode(Math.round(video.currentTime * 1000), source.media.duration_ms) : 0;
  }

  function mismatch(): void {
    if (url) unavailable("mismatch");
  }

  function wrongSource(): boolean {
    return !url || !source || video.src !== url || !!video.srcObject ||
      (video.readyState >= 1 && (!matchesVideo(video, url, source.media) || !durationMatches(source)));
  }

  function decodeFailed(): void {
    if (!url || !source) return;
    // Lack of decoder support gives no evidence that the file is inconsistent.
    if (wrongSource()) return mismatch();
    unavailable("failed");
  }

  function checkVideo(event: Event): void {
    if (!url || !source) return;
    if (wrongSource() || (video.readyState === 0 && state !== "loading")) return mismatch();
    if (event.type !== "loadeddata" && event.type !== "canplay") return;
    if (state !== "loading" || video.readyState < 2) return;
    clearTimeout(deadline);
    state = "ready";
    video.hidden = false;
    changed();
  }
  for (const event of ["loadedmetadata", "durationchange", "loadeddata", "canplay", "resize", "emptied", "loadstart"]) {
    video.addEventListener(event, checkVideo);
  }
  video.addEventListener("error", decodeFailed);
  for (const event of ["play", "pause", "ended", "timeupdate", "seeking", "seeked"]) {
    video.addEventListener(event, e => {
      checkVideo(e);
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
    select, close, toggle, seek, ready, playing, position, mismatch,
    canUpload: (draft: RecordingDraft) => selected(draft) && uploadable(),
    async verifyUpload(draft: RecordingDraft) {
      const current = source;
      return !!current && selected(draft) && await currentRevision(current) && current === source && uploadable();
    },
    get state() { return state; },
    get hasMedia() { return uploadable(); },
  };
}

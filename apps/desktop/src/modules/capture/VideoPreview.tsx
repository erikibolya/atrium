import * as React from "react";
import {
  DEFAULT_MARKER_TOLERANCE_MS, clampTimecode, formatTimecode, msToSeconds, secondsToMs,
} from "@atrium/annotations";
import { IconButton } from "@atrium/ui";
import { Pause, Play } from "lucide-react";
import { MAX_VIDEO_BYTES } from "./draft";
import { useCaptureI18n } from "./i18n";
import type { DesktopCaptureDraft } from "./types";

export interface VideoNavigation {
  seek: (timeMs: number) => boolean;
}

// Drafts contain validated base64 data. Never make a URL from a bundle an
// element source. Decode in multiples of four to bound the temporary strings.
function videoBlob(data: string, mime: string, size: number): Blob {
  const prefix = `data:${mime};base64,`;
  if ((mime !== "video/webm" && mime !== "video/mp4") || !data.startsWith(prefix) ||
      size <= 0 || size > MAX_VIDEO_BYTES || data.length - prefix.length !== Math.ceil(size / 3) * 4) {
    throw new Error("Invalid local video");
  }
  const parts: BlobPart[] = [];
  const chunkSize = 256 * 1024;
  for (let i = prefix.length; i < data.length; i += chunkSize) {
    const binary = atob(data.slice(i, i + chunkSize));
    const bytes = new Uint8Array(binary.length);
    for (let n = 0; n < binary.length; n++) bytes[n] = binary.charCodeAt(n);
    parts.push(bytes);
  }
  const blob = new Blob(parts, { type: mime });
  if (blob.size !== size) throw new Error("Invalid local video size");
  return blob;
}

/** Playback belongs to this editor session. Only note navigation leaves the editor. */
export function useVideoPreview(
  draft: DesktopCaptureDraft,
  cancelDraw: () => void,
  onNavigation?: (player: VideoNavigation | null) => void,
) {
  const ref = React.useRef<HTMLVideoElement>(null);
  const playRequest = React.useRef(0);
  const [state, setState] = React.useState<"loading" | "ready" | "failed">("loading");
  const [playing, setPlaying] = React.useState(false);
  const [position, setPosition] = React.useState(0);
  const ready = state === "ready";
  const data = draft.kind === "video" ? draft.media_data_url : null;
  const { mime, size_bytes, width, height } = draft.media;
  const duration = draft.media.duration_ms ?? 0;
  const portalClip = draft.capture_source_id === "portal:screen" || draft.capture_source_id === "portal:window";

  const pause = React.useCallback((video: HTMLVideoElement) => {
    ++playRequest.current;
    if (!video.paused) video.pause();
    setPlaying(false);
  }, []);

  React.useEffect(() => {
    const video = ref.current;
    if (!video || !data) return;
    let url: string;
    try {
      url = URL.createObjectURL(videoBlob(data, mime, size_bytes));
    } catch {
      setState("failed");
      return;
    }
    video.muted = true;
    video.src = url;
    const pauseWhenHidden = (event: Event) => {
      if (document.hidden || event.type === "pagehide") {
        cancelDraw();
        pause(video);
      }
    };
    document.addEventListener("visibilitychange", pauseWhenHidden);
    window.addEventListener("pagehide", pauseWhenHidden);
    return () => {
      document.removeEventListener("visibilitychange", pauseWhenHidden);
      window.removeEventListener("pagehide", pauseWhenHidden);
      ++playRequest.current;
      if (!video.paused) video.pause();
      video.removeAttribute("src");
      URL.revokeObjectURL(url);
    };
  }, [cancelDraw, data, mime, pause, size_bytes]);

  const fail = React.useCallback(() => {
    cancelDraw();
    setState("failed");
    if (ref.current) pause(ref.current);
  }, [cancelDraw, pause]);

  const checkFrame = React.useCallback(() => {
    const video = ref.current;
    if (!video || video.error || video.videoWidth !== width || video.videoHeight !== height ||
        !Number.isFinite(video.duration) || video.duration <= 0 ||
        Math.abs(secondsToMs(video.duration) - duration) > DEFAULT_MARKER_TOLERANCE_MS) {
      fail();
      return;
    }
    if (video.readyState >= HTMLMediaElement.HAVE_CURRENT_DATA) {
      setState(previous => previous === "failed" ? previous : "ready");
    }
  }, [duration, fail, height, width]);

  // A file can switch dimensions as it decodes. Never place marks on
  // letterboxed pixels using coordinates from an earlier frame.
  React.useLayoutEffect(() => {
    const video = ref.current;
    if (!ready || !video) return;
    video.addEventListener("resize", checkFrame);
    video.addEventListener("durationchange", checkFrame);
    return () => {
      video.removeEventListener("resize", checkFrame);
      video.removeEventListener("durationchange", checkFrame);
    };
  }, [checkFrame, ready]);

  const readTime = React.useCallback(() => {
    const video = ref.current;
    if (!video || !Number.isFinite(video.currentTime)) return null;
    const ms = clampTimecode(video.currentTime * 1000, duration);
    setPosition(ms);
    return ms;
  }, [duration]);

  // timeupdate alone can arrive a quarter of a second apart. Sample the
  // media clock while playing so short markers appear on the right frame.
  React.useEffect(() => {
    if (!playing || !ready) return;
    let id: number;
    const tick = () => {
      readTime();
      id = requestAnimationFrame(tick);
    };
    id = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(id);
  }, [playing, ready, readTime]);

  const seek = React.useCallback((timeMs: number) => {
    const video = ref.current;
    if (!ready || !video || video.error) return false;
    cancelDraw();
    pause(video);
    try {
      video.currentTime = msToSeconds(clampTimecode(timeMs, duration));
      readTime();
      return true;
    } catch {
      fail();
      return false;
    }
  }, [cancelDraw, duration, fail, pause, readTime, ready]);
  React.useLayoutEffect(() => {
    if (!onNavigation || !ready) return;
    onNavigation({ seek });
    return () => onNavigation(null);
  }, [ready, seek, onNavigation]);

  function pauseAtFrame() {
    const video = ref.current;
    if (!ready || !video || video.error || video.seeking || video.readyState < HTMLMediaElement.HAVE_CURRENT_DATA) {
      return null;
    }
    pause(video);
    return readTime();
  }

  async function toggle() {
    const video = ref.current;
    if (!ready || !video || document.hidden) return;
    if (!video.paused) {
      pause(video);
      return;
    }
    cancelDraw();
    const request = ++playRequest.current;
    try {
      await video.play();
    } catch (error) {
      // A seek or a pause can supersede play() before its promise resolves.
      if (ref.current === video && request === playRequest.current &&
          !(error instanceof DOMException && error.name === "AbortError")) fail();
    }
  }

  function stopped() {
    setPlaying(false);
    readTime();
  }

  return {
    ready, failed: state === "failed", playing, position, duration, pauseAtFrame, seek, toggle,
    videoProps: {
      ref, muted: true, playsInline: true, disableRemotePlayback: true, disablePictureInPicture: true,
      // Avoid WebKitGTK's download buffer for local portal WebMs. Prefetching
      // the entire blob can corrupt range reads when the demuxer seeks.
      preload: portalClip ? "metadata" as const : undefined,
      onLoadedData: checkFrame, onError: fail,
      onPlay: () => {
        const video = ref.current;
        if (!video || video.paused) return;
        cancelDraw();
        if (document.hidden || !ready) pause(video);
        else setPlaying(true);
      },
      onPause: stopped, onEnded: stopped, onSeeking: cancelDraw, onSeeked: readTime, onTimeUpdate: readTime,
    },
  };
}

export function VideoControls({ player }: { player: ReturnType<typeof useVideoPreview> }) {
  const { t } = useCaptureI18n();
  const label = t(player.playing ? "capture.video.pause" : "capture.video.play");
  const time = formatTimecode(player.position);
  if (player.failed) {
    return <p role="alert" className="shrink-0 border-t border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger">
      {t("capture.video.playbackFailed")}
    </p>;
  }
  return (
    <div className="flex shrink-0 items-center gap-2 border-t border-subtle bg-panel px-2 py-1">
      <IconButton label={label} title={label} disabled={!player.ready} variant="ghost" size="md"
        onClick={() => void player.toggle()}>
        {player.playing ? <Pause aria-hidden="true" /> : <Play aria-hidden="true" />}
      </IconButton>
      <input type="range" min={0} max={player.duration} step={1} value={player.position}
        aria-label={t("capture.video.position")} aria-valuetext={time} disabled={!player.ready}
        onChange={event => player.seek(event.currentTarget.valueAsNumber)}
        className="min-w-0 flex-1 accent-brand focus-visible:outline-2 focus-visible:outline-focus-ring" />
      <span className="shrink-0 font-mono text-xs tabular-nums text-secondary">
        {time} / {formatTimecode(player.duration)}
      </span>
    </div>
  );
}

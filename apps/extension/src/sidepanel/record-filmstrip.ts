import { formatTimecode } from "@atrium/annotations";
import { t, type Language } from "../lib/i18n.ts";
import type { RecordingMediaInfo } from "../lib/recording-drafts.ts";

type Status = "idle" | "loading" | "ready" | "resolution" | "unseekable" | "failed";
const MAX_FRAMES = 5;
const DECODE_LIMIT_MS = 12_000;

function oversized(width: number, height: number): boolean {
  return Math.max(width, height) > 1920 || width * height > 1920 * 1080;
}

function canSeek(ranges: TimeRanges, seconds: number): boolean {
  for (let i = 0; i < ranges.length; i++) {
    if (ranges.start(i) <= seconds && seconds < ranges.end(i)) return true;
  }
  return false;
}

interface Elements {
  player: HTMLVideoElement;
  panel: HTMLElement;
  toggle: HTMLButtonElement;
  status: HTMLElement;
  frames: HTMLElement;
}

/** Borrow the preview's local URL. Only an explicit thumbnail click seeks the player. */
export function bindFilmstrip({ player, panel, toggle, status, frames }: Elements, seek: (ms: number) => void) {
  let media: RecordingMediaInfo | null = null;
  let language: Language = "en";
  let state: Status = "idle";
  let stopDecoder: (() => void) | undefined;
  let buttons: HTMLButtonElement[] = [];

  function render(): void {
    panel.hidden = !media;
    frames.hidden = state !== "ready";
    toggle.setAttribute("aria-expanded", String(!frames.hidden));
    toggle.textContent = t(state === "ready" ? "record.frames.hide"
      : state === "loading" ? "record.cancel" : "record.frames.show", undefined, language);
    status.textContent = state === "idle" ? "" : t(`record.frames.${state}`, { count: buttons.length }, language);
    status.dataset.tone = ["resolution", "unseekable", "failed"].includes(state) ? "warn" : "";
    buttons.forEach(button => {
      button.setAttribute("aria-label", t("record.frames.jump", { time: button.textContent ?? "" }, language));
    });
  }

  function finish(next: Status): void {
    stopDecoder?.();
    stopDecoder = undefined;
    state = next;
    if (next !== "ready") buttons = [];
    frames.replaceChildren(...buttons);
    render();
  }

  function clear(): void {
    media = null;
    finish("idle");
  }

  function addFrame(video: HTMLVideoElement, ms: number): void {
    const canvas = document.createElement("canvas");
    const scale = Math.min(1, 160 / video.videoWidth, 90 / video.videoHeight);
    canvas.width = Math.max(1, Math.round(video.videoWidth * scale));
    canvas.height = Math.max(1, Math.round(video.videoHeight * scale));
    canvas.setAttribute("aria-hidden", "true");
    const context = canvas.getContext("2d");
    if (!context) throw new Error("Canvas unavailable");
    context.drawImage(video, 0, 0, canvas.width, canvas.height);

    const button = document.createElement("button");
    button.type = "button";
    button.className = "button record-frame";
    const time = document.createElement("span");
    time.textContent = formatTimecode(ms);
    button.append(canvas, time);
    button.addEventListener("click", () => {
      if (state === "ready" && buttons.includes(button)) seek(ms);
    });
    button.addEventListener("keydown", event => {
      const index = buttons.indexOf(button);
      if (index < 0) return;
      const target = { ArrowRight: index + 1, ArrowLeft: index - 1, Home: 0, End: buttons.length - 1 };
      if (!Object.hasOwn(target, event.key)) return;
      event.preventDefault();
      buttons[target[event.key as keyof typeof target]]?.focus();
    });
    buttons.push(button);
  }

  function start(info: RecordingMediaInfo): void {
    if (oversized(info.width, info.height) || oversized(player.videoWidth, player.videoHeight)) {
      return finish("resolution");
    }
    if (!player.src.startsWith("blob:")) return finish("failed");
    const decoder = document.createElement("video");
    decoder.muted = true;
    decoder.playsInline = true;
    decoder.preload = "auto";
    let span = info.duration_ms;
    let count = Math.min(MAX_FRAMES, info.frame_count, info.duration_ms);
    let target: number | undefined;

    function fail(): void {
      finish("failed");
    }
    function advance(): void {
      try {
        const { videoWidth, videoHeight, duration, currentTime } = decoder;
        if (oversized(videoWidth, videoHeight)) return finish("resolution");
        if (!videoWidth || !videoHeight || decoder.readyState < 2) return fail();
        const available = Math.floor(Math.min(span, duration * 1000));
        if (!Number.isFinite(available) || available < 1) return finish("unseekable");
        if (available < span) {
          // A MediaRecorder WebM may start at Infinity and report its real
          // duration only near EOF. Rebuild all midpoints on one time scale,
          // keeping the same decoder, cancellation and overall time limit.
          span = available;
          count = Math.min(count, span);
          buttons = [];
        } else if (target !== undefined) {
          if (Math.abs(currentTime - target) > 0.001) return finish("unseekable");
          addFrame(decoder, Math.round(currentTime * 1000));
          if (buttons.length === count) return finish("ready");
        }
        // Midpoints avoid the end-of-stream boundary. WebM duration may be Infinity.
        target = Math.floor((buttons.length + 0.5) * span / count) / 1000;
        if (!canSeek(decoder.seekable, target)) return finish("unseekable");
        decoder.currentTime = target;
      } catch {
        fail();
      }
    }

    const timer = window.setTimeout(fail, DECODE_LIMIT_MS);
    stopDecoder = () => {
      window.clearTimeout(timer);
      decoder.removeEventListener("loadeddata", advance);
      decoder.removeEventListener("seeked", advance);
      decoder.removeEventListener("error", fail);
      decoder.removeAttribute("src");
      decoder.load();
    };
    decoder.addEventListener("loadeddata", advance);
    decoder.addEventListener("seeked", advance);
    decoder.addEventListener("error", fail);
    state = "loading";
    render();
    decoder.src = player.src;
  }

  toggle.addEventListener("click", () => {
    if (!media) return;
    if (state === "loading" || state === "ready") finish("idle");
    else start(media);
  });
  return {
    clear,
    show(info: RecordingMediaInfo, locale: Language) {
      language = locale;
      media = info;
      render();
    },
  };
}

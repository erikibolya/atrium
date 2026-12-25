/**
 * MV3 offscreen document: owns the tab capture MediaStream and MediaRecorder pipeline only while
 * an explicit user-started recording is active. No storage, config, tokens or UI live here; chunks
 * and bounded metadata are sent to the background service worker over runtime messages.
 */
import { MSG } from "../lib/messages.ts";
import {
  OffscreenRecorder,
  resolveRecordingConfig,
  type MediaStreamLike,
  type RecorderDeps,
  type RecordingConfig,
} from "./recorder-core.ts";

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

async function blobToBase64(blob: Blob): Promise<string> {
  return bytesToBase64(new Uint8Array(await blob.arrayBuffer()));
}

export interface OffscreenRuntime {
  sendMessage(message: unknown): Promise<unknown> | void;
  addListener(
    listener: (
      message: unknown,
      sender: unknown,
      sendResponse: (response: unknown) => void,
    ) => boolean | void,
  ): void;
}

export interface OffscreenHandlerDeps {
  getUserMedia?: (constraints: MediaStreamConstraints) => Promise<MediaStreamLike>;
  createRecorder?: RecorderDeps["createRecorder"];
  isTypeSupported?: (mime: string) => boolean;
  nowMs?: () => number;
  setTimer?: RecorderDeps["setTimer"];
  clearTimer?: RecorderDeps["clearTimer"];
  send?(message: unknown): Promise<unknown> | void;
}

interface StartMessage {
  type?: string;
  recordingId?: unknown;
  streamId?: unknown;
  config?: Partial<RecordingConfig>;
}

export function createOffscreenHandler(
  runtime: OffscreenRuntime,
  deps: OffscreenHandlerDeps = {},
): {
  handleMessage(message: unknown): { ok: boolean; error?: string };
} {
  const send = (message: unknown): void => {
    const target = deps.send ?? runtime.sendMessage.bind(runtime);
    try {
      const result = target(message);
      if (result && typeof (result as Promise<unknown>).catch === "function") {
        (result as Promise<unknown>).catch(() => {});
      }
    } catch {
      // The background may be restarting; the offscreen document is torn down with the session.
    }
  };
  let activeId: string | null = null;
  let chunkSeq = 0;
  let recorder: OffscreenRecorder | null = null;
  let chunkChain: Promise<void> = Promise.resolve();

  const buildRecorder = (recordingId: string): OffscreenRecorder => {
    const coreDeps: RecorderDeps = {
      createRecorder: deps.createRecorder,
      isTypeSupported: deps.isTypeSupported,
      nowMs: deps.nowMs,
      setTimer: deps.setTimer,
      clearTimer: deps.clearTimer,
      onChunk: (blob, cumulativeBytes) => {
        chunkSeq += 1;
        const seq = chunkSeq;
        // Serialize chunk delivery so MediaRecorder chunks arrive in order before completion.
        chunkChain = chunkChain
          .then(async () => {
            const data = await blobToBase64(blob);
            send({
              type: MSG.recordingChunk,
              recordingId,
              seq,
              mime: blob.type || "video/webm",
              size_bytes: blob.size,
              data_base64: data,
            });
          })
          .catch(() => {
            send({
              type: MSG.recordingErrorEvent,
              recordingId,
              code: "recording_chunk_failed",
              message: "Could not transfer a recording chunk.",
            });
          });
        void cumulativeBytes;
      },
      onWarning: (warning) => {
        send({
          type: MSG.recordingWarningEvent,
          recordingId,
          code: warning.code,
          detail: warning.detail,
        });
      },
      onState: (state) => {
        send({ type: MSG.recordingStateEvent, recordingId, state });
      },
      onStop: (result) => {
        activeId = null;
        void chunkChain.then(() => {
          send({ type: MSG.recordingCompleteEvent, ...result });
        });
      },
      onError: (code, message) => {
        activeId = null;
        send({ type: MSG.recordingErrorEvent, recordingId, code, message });
      },
    };
    return new OffscreenRecorder(coreDeps);
  };

  const stopAndRelease = (cancel: boolean): void => {
    const current = recorder;
    recorder = null;
    if (current) {
      if (cancel) current.cancel();
      else current.stop("user");
    }
    if (cancel) {
      activeId = null;
      send({ type: MSG.recordingStateEvent, recordingId: null, state: "cancelled" });
    } else if (!current || (current.state !== "stopping" && current.state !== "stopped")) {
      // Stop arrived before getUserMedia/MediaRecorder started; release the pending start.
      activeId = null;
    }
  };

  const handleMessage = (message: unknown): { ok: boolean; error?: string } => {
    if (!message || typeof message !== "object") return { ok: false, error: "malformed_request" };
    const typed = message as StartMessage;
    if (typed.type === MSG.offscreenRecordingStart) {
      if (recorder && activeId) return { ok: false, error: "already_recording" };
      const recordingId = typeof typed.recordingId === "string" && typed.recordingId ? typed.recordingId : "";
      const streamId = typeof typed.streamId === "string" && typed.streamId ? typed.streamId : "";
      if (!recordingId || !streamId) return { ok: false, error: "malformed_request" };
      const config = resolveRecordingConfig(typed.config);
      const getUserMedia =
        deps.getUserMedia ??
        ((constraints: MediaStreamConstraints) =>
          navigator.mediaDevices.getUserMedia(constraints) as unknown as Promise<MediaStreamLike>);
      const constraints = {
        audio: false,
        video: {
          mandatory: {
            chromeMediaSource: "tab",
            chromeMediaSourceId: streamId,
          },
          width: { max: config.maxWidth },
          height: { max: config.maxHeight },
          frameRate: { max: config.fps },
        },
      } as unknown as MediaStreamConstraints;
      activeId = recordingId;
      chunkSeq = 0;
      recorder = buildRecorder(recordingId);
      void getUserMedia(constraints)
        .then((stream) => {
          if (activeId !== recordingId || !recorder) {
            for (const track of stream.getTracks()) track.stop();
            return;
          }
          const started = recorder.start({ recordingId, stream, config });
          if (!started.ok) {
            activeId = null;
            recorder = null;
            send({
              type: MSG.recordingErrorEvent,
              recordingId,
              code: started.code,
              message: started.message,
            });
          }
        })
        .catch(() => {
          activeId = null;
          recorder = null;
          send({
            type: MSG.recordingErrorEvent,
            recordingId,
            code: "tab_capture_unavailable",
            message: "The tab could not be captured for recording.",
          });
        });
      return { ok: true };
    }
    if (typed.type === MSG.offscreenRecordingStop) {
      if (!recorder) return { ok: false, error: "not_recording" };
      stopAndRelease(false);
      return { ok: true };
    }
    if (typed.type === MSG.offscreenRecordingCancel) {
      if (!recorder && !activeId) return { ok: false, error: "not_recording" };
      stopAndRelease(true);
      return { ok: true };
    }
    return { ok: false, error: "unknown_message" };
  };

  runtime.addListener((message, _sender, sendResponse) => {
    const response = handleMessage(message);
    sendResponse({ ok: response.ok, ...(response.error ? { error: response.error } : {}) });
    return false;
  });

  return { handleMessage };
}

function chromeRuntime(): OffscreenRuntime | null {
  const api = (globalThis as { chrome?: typeof chrome }).chrome;
  if (!api?.runtime?.onMessage || !api.runtime.sendMessage) return null;
  return {
    sendMessage: (message) => api.runtime.sendMessage(message as never) as Promise<unknown>,
    addListener: (listener) => {
      api.runtime.onMessage.addListener((message, sender, sendResponse) => {
        const result = listener(message, sender, sendResponse);
        return result === true;
      });
    },
  };
}

const runtime = chromeRuntime();
if (runtime) createOffscreenHandler(runtime);

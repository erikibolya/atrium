/**
 * MV3 offscreen document: owns the tab capture MediaStream and MediaRecorder pipeline only while
 * an explicit user-started recording is active. No storage, config, tokens or UI live here; chunks
 * and bounded metadata are sent to the background service worker over runtime messages.
 */
import { MSG } from "../lib/messages.ts";
import {
  OffscreenRecorder,
  RECORDING_PROBE,
  TRANSFER_BYTES,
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
  const send = deps.send ?? runtime.sendMessage.bind(runtime);
  let activeId: string | null = null;
  let recorder: OffscreenRecorder | null = null;

  const release = (): void => {
    const current = recorder;
    recorder = null;
    activeId = null;
    current?.cancel();
  };

  const buildRecorder = (recordingId: string): OffscreenRecorder => {
    let seq = 0;
    let delivery = Promise.resolve();
    const fail = (code: string, message: string): void => {
      if (recorder !== current) return;
      release();
      void Promise.resolve().then(() => send({ type: MSG.recordingErrorEvent, recordingId, code, message }))
        .catch(() => {});
    };
    const current = new OffscreenRecorder({
      createRecorder: deps.createRecorder,
      isTypeSupported: deps.isTypeSupported,
      nowMs: deps.nowMs,
      setTimer: deps.setTimer,
      clearTimer: deps.clearTimer,
      streamOnly: true,
      onChunk: (blob) => {
        // Chrome messages are JSON. Bound each conversion and wait for durable acknowledgement.
        delivery = delivery.then(async () => {
          for (let offset = 0; offset < blob.size && recorder === current; offset += TRANSFER_BYTES) {
            const part = blob.slice(offset, offset + TRANSFER_BYTES, blob.type);
            const data = await blobToBase64(part);
            if (recorder !== current) return;
            const reply = await send({
              type: MSG.recordingChunk, recordingId, seq: ++seq, mime: part.type,
              size_bytes: part.size, data_base64: data,
            }) as { ok?: boolean; status?: { state?: string } } | undefined;
            if (reply?.ok === false || reply?.status?.state === "error") throw new Error();
          }
        }).catch(() => fail("recording_chunk_failed", "Could not transfer a recording chunk."));
      },
      onWarning: (warning) => {
        void Promise.resolve().then(() => recorder === current &&
          send({ type: MSG.recordingWarningEvent, recordingId, ...warning })).catch(() => {});
      },
      onStop: (result) => {
        void delivery.then(async () => {
          if (recorder !== current) return;
          await send({ type: MSG.recordingCompleteEvent, ...result, recordingId, chunks: seq });
          if (recorder === current) release();
        }).catch(() => fail("recording_finalize_failed", "Could not complete the recording."));
      },
      onError: fail,
    });
    return current;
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
          // Chromium's tab stream uses legacy mandatory constraints. Mixing
          // them with width/height/frameRate at the top level rejects the stream.
          mandatory: {
            chromeMediaSource: "tab",
            chromeMediaSourceId: streamId,
            maxWidth: config.maxWidth,
            maxHeight: config.maxHeight,
            maxFrameRate: config.fps,
          },
        },
      } as unknown as MediaStreamConstraints;
      activeId = recordingId;
      const current = buildRecorder(recordingId);
      recorder = current;
      void Promise.resolve().then(() => getUserMedia(constraints))
        .then((stream) => {
          if (recorder !== current) {
            for (const track of stream.getTracks()) track.stop();
            return;
          }
          current.start({ recordingId, stream, config });
        })
        .catch(() => {
          if (recorder !== current) return;
          release();
          return send({ type: MSG.recordingErrorEvent, recordingId, code: "tab_capture_unavailable",
            message: "The tab could not be captured for recording." });
        }).catch(() => {});
      return { ok: true };
    }
    if (!recorder || (typed.recordingId !== undefined && typed.recordingId !== activeId)) {
      return { ok: false, error: "not_recording" };
    }
    if (typed.type === RECORDING_PROBE) return { ok: true };
    if (typed.type === MSG.offscreenRecordingStop) {
      if (recorder.state === "idle") {
        release();
        return { ok: false, error: "recording_not_started" };
      }
      recorder.stop("user");
      return { ok: true };
    }
    if (typed.type === MSG.offscreenRecordingCancel) {
      release();
      return { ok: true };
    }
    return { ok: false, error: "unknown_message" };
  };

  runtime.addListener((message, sender, sendResponse) => {
    // Never race the worker to respond to panel/router traffic or accept content-script commands.
    const command = message as StartMessage | null;
    if (!command || (command.type !== MSG.offscreenRecordingStart && command.type !== MSG.offscreenRecordingStop &&
        command.type !== MSG.offscreenRecordingCancel && command.type !== RECORDING_PROBE)) return false;
    if ((sender as chrome.runtime.MessageSender | undefined)?.tab || !command.recordingId) return false;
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
    async sendMessage(message) {
      const response = await api.runtime.sendMessage(message as never);
      if (response?.ok !== true) throw new Error("Recording event was not acknowledged.");
      return response;
    },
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

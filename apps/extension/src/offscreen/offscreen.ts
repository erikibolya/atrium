/**
 * MV3 offscreen document: owns the tab capture MediaStream and MediaRecorder pipeline only while
 * an explicit user-started recording is active. The worker stores chunks. After acknowledgement
 * this document reads the single local recording for decoding. It has no account or token access.
 */
import { isRecord, MSG } from "../lib/messages.ts";
import { inspectRecording } from "./inspect.ts";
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
  inspectRecording?: typeof inspectRecording;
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
  handleMessage(message: unknown): { ok: boolean; error?: string; captureStopped?: boolean };
} {
  const send = deps.send ?? runtime.sendMessage.bind(runtime);
  let activeId: string | null = null;
  let recorder: OffscreenRecorder | null = null;
  let inspection: AbortController | null = null;

  const release = (): void => {
    const current = recorder;
    recorder = null;
    activeId = null;
    inspection?.abort();
    inspection = null;
    current?.cancel();
  };

  const buildRecorder = (recordingId: string, config: RecordingConfig): OffscreenRecorder => {
    let seq = 0;
    let delivery = Promise.resolve();
    let stopping: Promise<void> | undefined;
    const requireAck = (reply: unknown, phase: "chunk" | "stopping" | "complete"): void => {
      // The router also returns ok:true when the manager reports a failed operation.
      const status = isRecord(reply) && reply.ok === true ? reply.status : null;
      if (!isRecord(status) || status.kind !== "video" || status.recording_id !== recordingId ||
          status.error != null) throw new Error("Invalid recording acknowledgement.");
      if (phase === "complete") {
        if (status.state === "ready" && status.draft_id === recordingId) return;
      } else if (status.state === "processing" || (phase === "chunk" && status.state === "recording")) {
        return;
      }
      throw new Error("Unexpected recording state.");
    };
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
      onState: (state) => {
        if (state !== "stopping") return;
        // Stop the debugger independently of any outstanding chunk transfer.
        stopping = Promise.resolve().then(async () => {
          if (recorder !== current) return;
          const reply = await send({ type: MSG.recordingStateEvent, recordingId, state, captureStopped: current.captureStopped });
          requireAck(reply, "stopping");
        }).catch(() => fail("recording_stop_failed", "Could not confirm recording stop."));
      },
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
            });
            requireAck(reply, "chunk");
          }
        }).catch(() => fail("recording_chunk_failed", "Could not transfer a recording chunk."));
      },
      onWarning: (warning) => {
        void Promise.resolve().then(() => recorder === current &&
          send({ type: MSG.recordingWarningEvent, recordingId, ...warning })).catch(() => {});
      },
      onStop: (result) => {
        if (!stopping) return fail("recording_stop_failed", "Could not confirm recording stop.");
        void Promise.all([delivery, stopping]).then(async () => {
          if (recorder !== current) return;
          inspection = new AbortController();
          const verified = await (deps.inspectRecording ?? inspectRecording)(result, config, inspection.signal);
          if (recorder !== current) return;
          // The worker normally commits the draft and closes this document before replying.
          // Validate a surviving response only; never retry completion or delete media here.
          const reply = await send({ type: MSG.recordingCompleteEvent, ...result, ...verified, recordingId, chunks: seq });
          if (recorder !== current) return;
          requireAck(reply, "complete");
          release();
        }).catch(() => fail("recording_finalize_failed", "Could not complete the recording."));
      },
      onError: fail,
    });
    return current;
  };

  const handleMessage = (message: unknown): { ok: boolean; error?: string; captureStopped?: boolean } => {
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
      const current = buildRecorder(recordingId, config);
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
    if (typed.type === RECORDING_PROBE) return { ok: true, captureStopped: recorder.captureStopped };
    if (typed.type === MSG.offscreenRecordingStop) {
      if (recorder.state === "idle") {
        release();
        return { ok: false, error: "recording_not_started" };
      }
      recorder.stop("user");
      return { ok: true, captureStopped: recorder?.captureStopped === true };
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
    sendResponse(response);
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

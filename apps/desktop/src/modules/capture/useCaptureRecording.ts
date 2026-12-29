import * as React from "react";
import { createVideoDraft } from "./draft";
import { toCaptureApiError } from "./errors";
import type {
  CaptureDisplaySource,
  CaptureProvider,
  CaptureVideoResult,
  DesktopCaptureDraft,
} from "./types";

type Session = {
  provider: CaptureProvider;
  source: Parameters<typeof createVideoDraft>[1];
  projectId: string | null;
} & ({ phase: "starting" } | { phase: "active" | "closing"; id: string });

/** Only cancel a recording this window successfully started. Another window
 * can own the native recorder even when this provider advertises video. */
export function useCaptureRecording(now: () => Date, onNativeStop: () => void) {
  const session = React.useRef<Session | null>(null);
  const [recording, setRecording] = React.useState<{
    startedAt: number;
    elapsedMs: number;
    sourceName: string;
  } | null>(null);
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<unknown>(null);
  const locked = busy || recording !== null;
  const collect = React.useEffectEvent(onNativeStop);

  React.useLayoutEffect(() => {
    const abandon = () => {
      const owned = session.current;
      session.current = null;
      if (owned?.phase === "active") void owned.provider.cancelVideo(owned.id).catch(() => undefined);
    };
    window.addEventListener("pagehide", abandon);
    return () => {
      window.removeEventListener("pagehide", abandon);
      abandon();
    };
  }, []);

  const startedAt = recording?.startedAt;
  React.useEffect(() => {
    const owned = session.current;
    if (startedAt === undefined || owned?.phase !== "active" || !owned.provider.videoFinished) return;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    const inspect = async () => {
      // The portal can close before the duration limit. A missed response
      // leaves manual stop/cancel intact and never starts another recording.
      const ended = await owned.provider.videoFinished!(owned.id).catch(() => false);
      if (disposed || owned !== session.current || owned.phase !== "active") return;
      if (ended) collect();
      else timer = setTimeout(inspect, 750);
    };
    timer = setTimeout(inspect, 750);
    return () => {
      disposed = true;
      clearTimeout(timer);
    };
  }, [startedAt]);
  React.useEffect(() => {
    if (startedAt === undefined) return;
    const timer = setInterval(() => {
      const elapsedMs = Math.max(0, now().getTime() - startedAt);
      setRecording(previous => previous?.startedAt === startedAt ? { ...previous, elapsedMs } : previous);
    }, 250);
    return () => clearInterval(timer);
  }, [startedAt, now]);

  const start = async (
    provider: CaptureProvider, source: CaptureDisplaySource, projectId: string | null, duration: number,
  ) => {
    if (session.current) return;
    const owned: Session = {
      provider,
      source: { mode: source.kind, source_id: source.id, source_name: source.title },
      projectId,
      phase: "starting",
    };
    session.current = owned;
    setBusy(true);
    setError(null);
    try {
      const id = await provider.startVideo({ source_id: source.id, consent: true, max_duration_ms: duration });
      if (owned !== session.current) {
        await provider.cancelVideo(id).catch(() => undefined);
        return;
      }
      session.current = { ...owned, phase: "active", id };
      setRecording({ startedAt: now().getTime(), elapsedMs: 0, sourceName: source.title });
    } catch (reason) {
      if (owned !== session.current) return;
      session.current = null;
      setError(toCaptureApiError(reason));
    } finally {
      setBusy(false);
    }
  };

  const finish = async (keep: boolean): Promise<DesktopCaptureDraft | null> => {
    const owned = session.current;
    if (!owned || owned.phase !== "active") return null;
    owned.phase = "closing";
    setBusy(true);
    setError(null);
    let result: CaptureVideoResult | undefined;
    try {
      if (keep) result = await owned.provider.stopVideo(owned.id);
      else await owned.provider.cancelVideo(owned.id);
    } catch (reason) {
      const failure = toCaptureApiError(reason);
      const ended = failure.code === "video_not_recording" || failure.recordingEnded;
      if (owned !== session.current) {
        if (!ended) await owned.provider.cancelVideo(owned.id).catch(() => undefined);
        return null;
      }
      if (ended) {
        session.current = null;
        setRecording(null);
      } else {
        // A lost response cannot establish that the recorder stopped.
        owned.phase = "active";
      }
      setError(failure);
      return null;
    } finally {
      setBusy(false);
    }
    if (owned !== session.current) return null;
    session.current = null;
    setRecording(null);
    if (!result) return null;
    try {
      return createVideoDraft(result, owned.source, {
        now: now(), projectId: owned.projectId, taskId: null,
      });
    } catch (reason) {
      setError(toCaptureApiError(reason));
      return null;
    }
  };

  return { locked, recording, busy, error, clearError: () => setError(null), start, finish };
}

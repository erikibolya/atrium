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
} & ({ phase: "starting" } | { phase: "active" | "closing"; id: string; autoCollect: boolean });

type Phase = "idle" | "starting" | "recording" | "stopping" | "cancelling" | "cancelled";

/** Only cancel a recording this window successfully started. Another window
 * can own the native recorder even when this provider advertises video. */
export function useCaptureRecording(now: () => Date, onNativeStop: () => void) {
  const session = React.useRef<Session | null>(null);
  const [recording, setRecording] = React.useState<{
    startedAt: number;
    elapsedMs: number;
    durationMs: number;
    sourceName: string;
  } | null>(null);
  // A fast failed Stop/Cancel can be batched with the return to recording.
  // Restart observation even when React never renders the intermediate phase.
  const [transition, setTransition] = React.useState<{ phase: Phase }>({ phase: "idle" });
  const { phase } = transition;
  const setPhase = (next: Phase) => setTransition({ phase: next });
  const busy = phase === "starting" || phase === "stopping" || phase === "cancelling";
  const [error, setError] = React.useState<unknown>(null);
  const locked = busy || recording !== null;
  const collect = React.useEffectEvent(onNativeStop);

  React.useLayoutEffect(() => {
    const abandon = () => {
      const owned = session.current;
      session.current = null;
      if (owned?.phase === "active") void owned.provider.cancelVideo(owned.id, { abandon: true }).catch(() => undefined);
    };
    const leavePage = () => {
      abandon();
      // A back-forward cache restore must never revive stale controls.
      setRecording(null);
      setPhase("idle");
      setError(null);
    };
    window.addEventListener("pagehide", leavePage);
    return () => {
      window.removeEventListener("pagehide", leavePage);
      abandon();
    };
  }, []);

  const startedAt = recording?.startedAt;
  React.useEffect(() => {
    const owned = session.current;
    if (transition.phase !== "recording" || owned?.phase !== "active" || !owned.provider.videoFinished) return;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    const inspect = async () => {
      const ended = await owned.provider.videoFinished!(owned.id).catch(toCaptureApiError);
      if (disposed || owned !== session.current || owned.phase !== "active") return;
      // Only a definitive loss of ownership releases the controls. After a
      // failed Cancel, keep checking ownership but never collect automatically.
      if (typeof ended !== "boolean" && (ended.code === "video_not_recording" || ended.recordingEnded)) {
        session.current = null;
        setRecording(null);
        setTransition({ phase: "idle" });
        setError(ended);
      } else if (ended === true && owned.autoCollect) collect();
      else timer = setTimeout(inspect, 750);
    };
    timer = setTimeout(inspect, 750);
    return () => {
      disposed = true;
      clearTimeout(timer);
    };
  }, [transition]);
  React.useEffect(() => {
    if (startedAt === undefined || transition.phase !== "recording") return;
    const owned = session.current;
    const tick = () => {
      if (owned !== session.current || owned?.phase !== "active") return;
      const elapsed = performance.now() - startedAt;
      setRecording(previous => {
        if (previous?.startedAt !== startedAt) return previous;
        const elapsedMs = Math.min(previous.durationMs, Math.max(previous.elapsedMs, elapsed));
        return elapsedMs === previous.elapsedMs ? previous : { ...previous, elapsedMs };
      });
    };
    tick();
    const timer = setInterval(tick, 250);
    return () => clearInterval(timer);
  }, [startedAt, transition]);

  const start = async (
    provider: CaptureProvider, source: Pick<CaptureDisplaySource, "kind" | "id" | "title">,
    projectId: string | null, duration: number,
  ) => {
    if (session.current) return;
    const owned: Session = {
      provider,
      source: { mode: source.kind, source_id: source.id, source_name: source.title },
      projectId,
      phase: "starting",
    };
    session.current = owned;
    setPhase("starting");
    setError(null);
    try {
      const { recordingId: id, remainingMs } = await provider.startVideo({
        source_id: source.id, consent: true, max_duration_ms: duration,
      });
      if (owned !== session.current) {
        await provider.cancelVideo(id, { abandon: true }).catch(() => undefined);
        return;
      }
      session.current = { ...owned, phase: "active", id, autoCollect: true };
      const elapsedMs = duration - (remainingMs ?? duration);
      setRecording({ startedAt: performance.now() - elapsedMs, elapsedMs, durationMs: duration, sourceName: source.title });
      setPhase("recording");
    } catch (reason) {
      if (owned !== session.current) return;
      session.current = null;
      setError(toCaptureApiError(reason));
      setPhase("idle");
    }
  };

  const finish = async (keep: boolean): Promise<DesktopCaptureDraft | null> => {
    const owned = session.current;
    if (!owned || owned.phase !== "active") return null;
    owned.phase = "closing";
    // A pending poll can race a lost cancel response. Only the user's
    // subsequent explicit Stop can turn this session into a draft.
    owned.autoCollect = false;
    setPhase(keep ? "stopping" : "cancelling");
    setError(null);
    let result: CaptureVideoResult | undefined;
    try {
      if (keep) result = await owned.provider.stopVideo(owned.id);
      else await owned.provider.cancelVideo(owned.id);
    } catch (reason) {
      const failure = toCaptureApiError(reason);
      const ended = failure.code === "video_not_recording" || failure.recordingEnded;
      if (owned !== session.current) {
        if (!ended) await owned.provider.cancelVideo(owned.id, { abandon: true }).catch(() => undefined);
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
      setPhase(ended ? "idle" : "recording");
      return null;
    }
    if (owned !== session.current) return null;
    session.current = null;
    setPhase(keep ? "idle" : "cancelled");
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

  return { phase, locked, recording, busy, error, clearError: () => setError(null), start, finish };
}

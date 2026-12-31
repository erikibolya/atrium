import * as React from "react";
import { livePreviewUrl } from "./preview";
import type {
  DesignStudyDetailView,
  DesignVariantDetailView,
  StudioApi,
  StudioLivePreviewStatusView,
} from "./types";

// Timer throttling and system sleep can delay the deadline. Recheck on resume
// as well as at the deadline, even when the study has no realtime activity.
function useExpired(deadline: number) {
  const subscribe = React.useCallback((notify: () => void) => {
    if (!Number.isFinite(deadline)) return () => {};
    let timer: number | undefined;
    function check() {
      window.clearTimeout(timer);
      const remaining = deadline - Date.now();
      if (remaining > 0) timer = window.setTimeout(check, Math.min(remaining, 2_147_483_647));
      else notify();
    }
    check();
    window.addEventListener("focus", check);
    window.addEventListener("pageshow", check);
    document.addEventListener("visibilitychange", check);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("focus", check);
      window.removeEventListener("pageshow", check);
      document.removeEventListener("visibilitychange", check);
    };
  }, [deadline]);
  return React.useSyncExternalStore(subscribe, () => !Number.isFinite(deadline) || Date.now() >= deadline);
}

export function useLivePreview(
  api: StudioApi, projectId: string, studyId: string, study: DesignStudyDetailView,
  variant: DesignVariantDetailView | undefined, previewOrigin: string | undefined,
) {
  const [preview, setPreview] = React.useState<
    (StudioLivePreviewStatusView & { observedRevision: number }) | null
  >(null);
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<unknown>(null);
  const request = React.useRef(0);
  const sessionRevisions = React.useRef(new Map<string, number>());
  const accept = React.useCallback((status: StudioLivePreviewStatusView) => {
    const id = status.session?.id;
    const observedRevision = id ? sessionRevisions.current.get(id) ?? study.revision : study.revision;
    if (id) sessionRevisions.current.set(id, observedRevision);
    setPreview({ ...status, observedRevision });
  }, [study.revision]);

  React.useLayoutEffect(() => {
    const sequence = ++request.current;
    setPreview(null);
    setBusy(false);
    setError(null);
    if (!api.getLivePreview) return;
    void api.getLivePreview(projectId, studyId).then((status) => {
      if (sequence === request.current) accept(status);
    }).catch((caught: unknown) => {
      if (sequence === request.current) setError(caught);
    });
    return () => { request.current++; };
  }, [api, projectId, studyId, variant?.id, variant?.updated_at, accept]);

  async function change(action: "start" | "stop") {
    if (busy || !variant) return;
    const sequence = ++request.current;
    setBusy(true);
    setError(null);
    try {
      const status = action === "start"
        ? await api.startLivePreview?.(projectId, studyId, variant.id)
        : await api.stopLivePreview?.(projectId, studyId);
      if (sequence === request.current && status) accept(status);
    } catch (caught) {
      if (sequence === request.current) setError(caught);
    } finally {
      if (sequence === request.current) setBusy(false);
    }
  }

  const candidate = preview?.enabled && preview.session?.study_id === studyId
    ? preview.session : undefined;
  const session = candidate && variant &&
    preview?.observedRevision === study.revision && variant.study_id === studyId &&
    candidate.variant_id === variant.id &&
    Date.parse(candidate.started_at) >= Math.max(Date.parse(study.updated_at), Date.parse(variant.updated_at))
    ? candidate : undefined;
  // Stop applies to the whole study, even when another variant is selected.
  // A failed Stop requires reconciliation regardless of the frame deadline.
  const timed = candidate && !candidate.stopped_at &&
    (candidate.status === "ready" || candidate.status === "starting");
  const expired = useExpired(timed ? Date.parse(candidate.expires_at) : NaN);
  const active = Boolean(candidate && !candidate.stopped_at &&
    ((timed && !expired) || candidate.status === "stop_failed"));
  const status = session && timed && expired ? "expired" as const : session?.status;
  const rendered = variant?.state === "ready" || variant?.state === "approved";
  const frameUrl = session && active && rendered && status === "ready" && api.allowLiveFrame !== false
    ? livePreviewUrl(session.preview_url, session.id, previewOrigin)
    : null;
  return { preview, session, status, active, rendered, frameUrl, busy, error, change };
}

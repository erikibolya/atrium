import { useEffect, useMemo, useState } from "react";
import type { VisualProofArtifactView, VisualProofCompareView, VisualProofRoundView } from "@atrium/ui";
import type { AtriumApiClient } from "../../lib/api/client";
import { AtriumApiError } from "../../lib/api/errors";
import { rasterDimensions, verifiedRaster } from "../../lib/api/raster";
import { playableVideo, proofVideo, type ProofVideo } from "./video";

const maxBytes = 25 * 1024 * 1024;
const formats = new Set(["image/png", "image/jpeg", "image/webp"]);

/** Match the shared pane's primary visual. Never fetch unused history or active content. */
export function primaryMedia(files: VisualProofArtifactView[] = []) {
  return files.find(file => playableVideo(file) || (file.available &&
    (file.kind === "screenshot" || file.kind === "annotated_png" || file.kind === "contact_sheet") &&
    formats.has(file.mime) && file.size_bytes > 0 && file.size_bytes <= maxBytes));
}

interface Descriptor {
  state: string;
  artifact_id: string;
  project_id: string;
  mime: string;
  size_bytes: number;
  sha256: string;
}

async function preview(client: AtriumApiClient, projectId: string, file: VisualProofArtifactView, signal: AbortSignal) {
  if (file.width != null || file.height != null) rasterDimensions(file.width!, file.height!);
  const path = `/api/v1/artifacts/${file.artifact_id}/preview`;
  const { status, data } = await client.request<Descriptor>("GET", `${path}/descriptor`);
  signal.throwIfAborted();
  if (status !== 200 || data.state !== "available" || data.artifact_id !== file.artifact_id ||
      data.project_id !== projectId || data.mime !== file.mime || data.size_bytes !== file.size_bytes ||
      data.sha256 !== file.sha256) throw new Error("Unverified preview descriptor");
  const response = await client.rawBinary("GET", path);
  signal.throwIfAborted();
  if (response.status !== 200 || response.preview_state !== "available" || !response.body_base64 ||
      response.content_type?.split(";")[0]?.trim().toLowerCase() !== file.mime) {
    throw new Error("Unavailable proof preview");
  }
  return verifiedRaster(response.body_base64, file, maxBytes);
}

// Native invokes already in flight cannot be recalled. The deadline covers the whole
// operation, prevents follow-up calls and discards late results without issuing blob URLs.
export function readProof<T>(
  read: (signal: AbortSignal) => Promise<T>,
  accept: (result: T) => void,
  fail: (status?: number) => void,
) {
  const controller = new AbortController();
  const { signal } = controller;
  const timer = setTimeout(() => {
    controller.abort();
    fail();
  }, 15_000);
  void read(signal).then(result => {
    if (!signal.aborted) accept(result);
  }).catch((error: unknown) => {
    if (!signal.aborted) fail(error instanceof AtriumApiError ? error.status ?? undefined : undefined);
  }).finally(() => clearTimeout(timer));
  return () => {
    clearTimeout(timer);
    controller.abort();
  };
}

export function useProofMedia(
  client: AtriumApiClient, view: VisualProofCompareView, round: VisualProofRoundView | undefined,
  file: VisualProofArtifactView | undefined, onDenied: (status: number) => void,
) {
  const request = useMemo(() => file && round && { file, client, view, round }, [file, client, view, round]);
  const [result, setResult] = useState<{
    request: typeof request; url?: string; video?: ProofVideo; discard?: () => void;
  }>();
  useEffect(() => {
    if (!request) return;
    let url: string | undefined;
    let expiry: number | undefined;
    function release() {
      window.clearTimeout(expiry);
      if (url) URL.revokeObjectURL(url);
      url = undefined;
    }
    function discard() {
      if (!url) return;
      release();
      setResult({ request });
    }
    const stop = readProof<{ blob: Blob; video?: ProofVideo }>(
      async signal => request.file.kind === "video"
        ? proofVideo(request.client, request.view, request.round, request.file, signal)
        : { blob: await preview(request.client, request.view.project_id, request.file, signal) },
      ({ blob, video }) => {
        url = URL.createObjectURL(blob);
        setResult({ request, url, video, discard });
        const deadline = video?.expires ?? Infinity;
        if (deadline !== Infinity) {
          const schedule = () => {
            const remaining = deadline - Date.now();
            if (remaining <= 0) discard();
            else expiry = window.setTimeout(schedule, Math.min(remaining, 2_147_483_647));
          };
          schedule();
        }
      },
      status => {
        setResult({ request });
        if (status === 401 || status === 403 || status === 404) onDenied(status);
      },
    );
    return () => {
      stop();
      release();
    };
  }, [request, onDenied]);
  return {
    loading: !!request && result?.request !== request,
    url: request && result?.request === request ? result.url : undefined,
    video: request && result?.request === request ? result.video : undefined,
    discard: request && result?.request === request ? result.discard : undefined,
  };
}

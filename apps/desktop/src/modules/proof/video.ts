import { DEFAULT_MARKER_TOLERANCE_MS, SHA256_PATTERN, UUID_V7_PATTERN } from "@atrium/annotations";
import type { VisualProofArtifactView, VisualProofCompareView, VisualProofRoundView } from "@atrium/ui";
import { z } from "zod";
import type { AtriumApiClient } from "../../lib/api/client";
import { verifiedBlob } from "../../lib/api/verified-blob";

const maxBytes = 8 * 1024 * 1024;
const maxMs = 3_600_000;
const id = z.string().regex(UUID_V7_PATTERN);
const digest = z.string().regex(SHA256_PATTERN);
const mime = z.enum(["video/webm", "video/mp4"]);
const size = z.int().positive().max(maxBytes);
const duration = z.int().positive().max(maxMs);
const edge = z.int().positive().max(4096);
const dimensions = z.object({ width: edge, height: edge, duration_ms: duration });

// Keep only the original upload identity, even when another task copied its intake.
export const videoCapture = z.object({
  id, project_id: id, kind: z.literal("video"), status: z.literal("submitted"),
  created_by: z.object({ kind: z.literal("user"), id }),
  task_id: id.nullish(), run_id: id.nullish(), round_id: id,
  media: dimensions.extend({ artifact_id: id, mime, size_bytes: size, sha256: digest }),
});

const metadata = z.object({
  id, project_id: id, filename: z.string(), kind: z.string(), mime, size_bytes: size, sha256: digest,
  source: z.string(), active_content: z.literal(false),
  deleted_at: z.null().optional(), purged_at: z.null().optional(), deleted_by: z.null().optional(),
  retention_until: z.iso.datetime({ offset: true }).nullish(),
  task_id: id.nullish(), run_id: id.nullish(), uploaded_by: id.nullish(),
  worker_id: id.nullish(), worker_command_id: id.nullish(),
  metadata: z.object({ media: dimensions.partial().optional() }),
});

export function playableVideo(file: VisualProofArtifactView) {
  return file.kind === "video" && file.available && mime.safeParse(file.mime).success &&
    size.safeParse(file.size_bytes).success;
}

function check(ok: unknown): asserts ok {
  if (!ok) throw new Error("Unverified proof video");
}

// A container signature is an additional check after metadata, never a substitute
// for the digest or the browser's own decoder. Reject Matroska and non-video BMFF.
function checkHeader(data: string, type: string) {
  const byte = (offset: number) => data.charCodeAt(offset);
  if (type === "video/webm") {
    check(data.startsWith("\x1a\x45\xdf\xa3"));
    // The EBML header is a small, finite list of scalar elements. Its size and
    // the length of each field are EBML variable-length integers.
    let offset = 4;
    function length(limit: number) {
      const first = byte(offset++);
      const count = Math.clz32(first) - 23;
      check(count >= 1 && count <= 8 && offset + count - 1 <= limit);
      let n = first & (255 >> count);
      for (let i = 1; i < count; i++) n = n * 256 + byte(offset++);
      check(n < 2 ** (7 * count) - 1 && n <= 4096 && offset + n <= limit);
      return n;
    }
    const headerSize = length(data.length);
    const end = offset + headerSize;
    let webm = false;
    while (offset < end) {
      const count = Math.clz32(byte(offset)) - 23;
      check(count >= 1 && count <= 4 && offset + count < end);
      const key = data.slice(offset, offset + count);
      offset += count;
      const n = length(end);
      if (key === "\x42\x82") {
        check(!webm && data.slice(offset, offset + n) === "webm");
        webm = true;
      }
      offset += n;
    }
    check(webm && data.startsWith("\x18\x53\x80\x67", end) && end + 5 < data.length);
    return;
  }
  const box = ((byte(0) * 256 + byte(1)) * 256 + byte(2)) * 256 + byte(3);
  check(type === "video/mp4" && data.slice(4, 8) === "ftyp" &&
    box >= 16 && box <= 4096 && box % 4 === 0 && box + 8 <= data.length &&
    /^(?:isom|iso[2-9]|mp4[12]|avc1|M4V |MSNV)$/.test(data.slice(8, 12)));
}

export interface ProofVideo {
  width?: number;
  height?: number;
  duration_ms?: number;
  expires: number;
  mime: string;
}

function validPixels(width: number, height: number) {
  return width > 0 && height > 0 && width <= 4096 && height <= 4096 && width * height <= 4096 * 2160;
}

/** Recheck decoded dimensions when a track changes. MediaRecorder can initially
 * report infinite WebM duration; only allow this with a bounded declared length. */
export function matchesVideo(video: HTMLVideoElement, expected: ProofVideo) {
  const { videoWidth: w, videoHeight: h, duration, currentTime } = video;
  const limit = expected.duration_ms ?? maxMs;
  return !video.error && expected.expires > Date.now() && validPixels(w, h) &&
    (expected.width == null || (w === expected.width && h === expected.height)) &&
    currentTime * 1000 <= limit + DEFAULT_MARKER_TOLERANCE_MS &&
    (duration === Infinity
      ? expected.mime === "video/webm" && expected.duration_ms != null
      : duration > 0 && duration * 1000 <= maxMs && (expected.duration_ms == null ||
        Math.abs(duration * 1000 - expected.duration_ms) <= DEFAULT_MARKER_TOLERANCE_MS));
}

export async function proofVideo(
  client: AtriumApiClient, view: VisualProofCompareView, round: VisualProofRoundView,
  file: VisualProofArtifactView, signal: AbortSignal,
) {
  check(playableVideo(file) && round.task_id === view.task_id && round.project_id === view.project_id);
  let capture;
  if (round.kind !== "proof") {
    // Only the original capture is embedded in the comparison. A selected
    // revision must independently identify the bytes in that historical round.
    const original = round.capture_id === view.original_capture?.id;
    const response = original ? null : await client.request("GET", `/api/v1/captures/${round.capture_id}`);
    signal.throwIfAborted();
    check(original || response?.status === 200);
    capture = videoCapture.parse(original ? view.original_capture : response?.data);
    const { media } = capture;
    check(capture.project_id === view.project_id && capture.id === round.capture_id &&
      media.artifact_id === file.artifact_id && media.mime === file.mime && media.size_bytes === file.size_bytes &&
      media.sha256 === file.sha256 && (round.kind !== "revision" || capture.round_id === round.id));
  } else check(round.created_by.kind === "worker" && round.run_id);

  const path = `/api/v1/artifacts/${file.artifact_id}`;
  const { data, status } = await client.request("GET", `${path}/metadata`);
  signal.throwIfAborted();
  const meta = metadata.parse(data);
  const expires = meta.retention_until == null ? Infinity : Date.parse(meta.retention_until);
  check(status === 200 && meta.id === file.artifact_id && meta.project_id === view.project_id &&
    meta.filename === file.filename && meta.mime === file.mime && meta.size_bytes === file.size_bytes &&
    meta.sha256 === file.sha256 && expires > Date.now());
  if (capture) {
    check(meta.kind === "capture_media" && meta.source === "upload" &&
      !meta.worker_id && !meta.worker_command_id && meta.uploaded_by === capture.created_by.id &&
      (!meta.task_id || meta.task_id === capture.task_id) && (meta.run_id ?? null) === (capture.run_id ?? null));
  } else {
    check(meta.kind === "video" && meta.source === "worker" && !meta.uploaded_by &&
      meta.worker_id === round.created_by.id && meta.worker_command_id &&
      meta.task_id === round.task_id && meta.run_id === round.run_id);
  }
  const { width, height, duration_ms } = capture?.media ?? meta.metadata.media ?? {};
  check((width === undefined && height === undefined) ||
    (width && height && validPixels(width, height)));
  check((file.width == null && file.height == null) || (file.width === width && file.height === height));
  const video: ProofVideo = { width, height, duration_ms, expires, mime: meta.mime };
  const response = await client.rawBinary("GET", path);
  signal.throwIfAborted();
  check(response.status === 200 && response.body_base64 && expires > Date.now() &&
    response.content_type?.split(";")[0]?.trim().toLowerCase() === meta.mime);
  const blob = await verifiedBlob(response.body_base64, file, maxBytes, bytes => checkHeader(bytes, meta.mime));
  check(expires > Date.now());
  return { blob, video };
}

import { isUuidV7 } from "@atrium/annotations";
import type { ApiResponse, ProxyRequest } from "../../lib/runtime/types";

export type PreviewKind = "thumbnail" | "annotated_png" | "contact_sheet";
export type ReadPreview = (
  project: string, capture: string, kind: PreviewKind, signal: AbortSignal,
) => Promise<{ png: string; times?: number[] }>;

interface Derived {
  artifact_id: string;
  source_artifact_id: string;
  kind: PreviewKind;
  status: string;
  mime: string;
  sha256: string;
  size_bytes: number;
  width: number;
  height: number;
  timestamps_ms?: number[];
}

interface CaptureView {
  id: string;
  project_id: string;
  kind: string;
  source: string;
  status: string;
  media: { artifact_id: string; mime: string; width: number; height: number; duration_ms: number };
  derivation: { status: string; artifacts: Derived[] };
}

function check(condition: unknown): asserts condition {
  if (!condition) throw Error("Preview unavailable");
}

// Accept only the server encoder's static PNG layout. Bound the decoded surface
// before the webview sees it, even when a corrupt descriptor matches the hash.
async function verifyPng(encoded: string, item: Derived) {
  check(encoded.length === Math.ceil(item.size_bytes / 3) * 4);
  const raw = atob(encoded);
  check(raw.length === item.size_bytes && raw.startsWith("\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"));
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < bytes.length; i++) bytes[i] = raw.charCodeAt(i);
  const view = new DataView(bytes.buffer);
  check(view.getUint32(16) === item.width && view.getUint32(20) === item.height &&
    bytes[24] === 8 && bytes[25] === (item.kind === "contact_sheet" ? 2 : 6) &&
    bytes[26] === 0 && bytes[27] === 0 && bytes[28] === 0);
  let offset = 33;
  while (raw.slice(offset + 4, offset + 8) === "IDAT") {
    offset += 12 + view.getUint32(offset);
  }
  check(offset > 33 && raw.slice(offset) === "\x00\x00\x00\x00IEND\xaeB`\x82");
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  check(item.sha256 === `sha256:${Array.from(hash, b => b.toString(16).padStart(2, "0")).join("")}`);
}

export async function readPreview(
  request: (request: ProxyRequest) => Promise<ApiResponse>,
  project: string, capture: string, kind: PreviewKind, signal: AbortSignal,
) {
  async function get(path: string, binary = false) {
    signal.throwIfAborted();
    const response = await request({ method: "GET", path, ...(binary && { response_binary: true }) });
    signal.throwIfAborted();
    check(response.status === 200);
    return response;
  }
  check(isUuidV7(project) && isUuidV7(capture));
  const target: CaptureView = JSON.parse((await get(`/api/v1/captures/${capture}`)).body);
  const { media, derivation } = target;
  const video = kind === "contact_sheet";
  check(target.id === capture && target.project_id === project && target.source === "desktop" &&
    target.status === "submitted" && target.kind === (video ? "video" : "screenshot") &&
    media.mime === (video ? "video/webm" : "image/png") && isUuidV7(media.artifact_id) &&
    derivation.status === "ready" && Array.isArray(derivation.artifacts));
  const item = derivation.artifacts.find(a => a.kind === kind && a.status === "ready" &&
    a.source_artifact_id === media.artifact_id);
  check(item && isUuidV7(item.artifact_id) && item.artifact_id !== media.artifact_id &&
    item.mime === "image/png" && /^sha256:[a-f0-9]{64}$/.test(item.sha256) &&
    Number.isSafeInteger(item.size_bytes) && item.size_bytes > 0 &&
    item.size_bytes <= (kind === "annotated_png" ? 8 * 1024 * 1024 : 512 * 1024));
  const { width, height, timestamps_ms: times } = item;
  check(Number.isInteger(width) && width > 0 && Number.isInteger(height) && height > 0);
  if (video) {
    check(width <= 320 && height <= 180 && !(width % 2) && !(height % 2) &&
      Number.isInteger(media.duration_ms) && media.duration_ms <= 10_000 &&
      Array.isArray(times) && times.length === 4 && times.every((t, i) =>
        Number.isInteger(t) && t >= 0 && t <= media.duration_ms && (!i || t > times[i - 1]!)));
  } else if (kind === "thumbnail") {
    check(Math.max(width, height) <= 320);
  } else {
    check(width === media.width && height === media.height &&
      Math.max(width, height) <= 8192 && width * height <= 4096 * 2160);
  }
  const path = `/api/v1/artifacts/${item.artifact_id}/preview`;
  const descriptor = JSON.parse((await get(`${path}/descriptor`)).body);
  check(descriptor.state === "available" && descriptor.project_id === project &&
    descriptor.artifact_id === item.artifact_id && descriptor.mime === item.mime &&
    descriptor.size_bytes === item.size_bytes && descriptor.sha256 === item.sha256);
  const response = await get(path, true);
  check(response.preview_state === "available" && response.content_type === item.mime &&
    typeof response.body_base64 === "string");
  await verifyPng(response.body_base64, item);
  signal.throwIfAborted();
  return { png: response.body_base64, times: video ? times : undefined };
}

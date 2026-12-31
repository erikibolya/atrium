import { rasterDimensions, verifiedRaster } from "../../../lib/api/raster";
import type { BriefLinkView, BriefTransport, CursorPage } from "../types";

const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;
const maxBytes = 5 * 1024 * 1024;
const formats = ["image/png", "image/jpeg", "image/webp"];

function check(valid: unknown): asserts valid {
  if (!valid) throw new Error("Preview unavailable");
}

interface Artifact {
  artifact_id: string;
  sha256: string;
  kind?: string;
  mime?: string;
  size_bytes?: number;
  width?: number;
  height?: number;
}

interface Visual {
  id: string;
  project_id: string;
  status: string;
  media?: Artifact;
  artifacts?: Artifact[];
  round_number?: number;
  derivation?: { status: string; artifacts: (Artifact & { source_artifact_id: string; status: string })[] };
}

interface Descriptor {
  project_id: string;
  artifact_id: string;
  state: string;
  sha256: string;
  size_bytes: number;
  mime: string;
}

function selectArtifact(target: Visual, link: BriefLinkView) {
  // A capture's current round may differ from the linked immutable round.
  const source = link.kind === "capture" ? target.media :
    target.artifacts?.find(a => a.kind === "screenshot") ??
    target.artifacts?.find(a => a.kind === "annotated_png" || a.kind === "contact_sheet") ??
    target.artifacts?.find(a => a.kind === "video");
  check(source && uuid.test(source.artifact_id));
  const derived = target.derivation;
  const video = source.kind === "video" || source.mime?.startsWith("video/");
  const thumb = derived?.status === "ready" && derived.artifacts.find(a =>
    a.source_artifact_id === source.artifact_id && a.status === "ready" &&
    (video ? a.kind === "contact_sheet" : a.kind === "thumbnail" && a.mime === "image/png"));
  check(thumb || !video);
  return thumb || source;
}

export async function getVisualPreview(
  transport: BriefTransport, projectId: string, linksPath: string, link: BriefLinkView, signal: AbortSignal,
) {
  async function get<T>(path: string, previewBytes?: number) {
    signal.throwIfAborted();
    const response = await transport({ method: "GET", path, signal,
      ...(previewBytes ? { response: "data_url", previewBytes } : {}) });
    signal.throwIfAborted();
    check(response.ok && response.status === 200);
    return response.body as T;
  }

  async function verifyLink() {
    const page = await get<CursorPage<BriefLinkView>>(linksPath);
    check(page.items.some(item => item.id === link.id && item.brief_id === link.brief_id &&
      item.revision === link.revision && item.kind === link.kind && item.target_id === link.target_id &&
      item.target_revision === link.target_revision && item.broken === false));
  }

  check(!link.broken && (link.kind === "capture" || link.kind === "round") &&
    uuid.test(projectId) && uuid.test(link.brief_id) && uuid.test(link.target_id));
  await verifyLink();
  const target = await get<Visual>(`/api/v1/${link.kind}s/${link.target_id}`);
  check(target.id === link.target_id && target.project_id === projectId && target.status === "submitted");
  if (link.kind === "round") {
    check(Number.isSafeInteger(target.round_number) && target.round_number === link.target_revision);
  }
  const artifact = selectArtifact(target, link);
  check(uuid.test(artifact.artifact_id) && /^sha256:[a-f0-9]{64}$/.test(artifact.sha256));
  const path = `/api/v1/artifacts/${artifact.artifact_id}/preview`;
  const descriptor = await get<Descriptor>(`${path}/descriptor`);
  const { mime, size_bytes: size } = descriptor;
  check(descriptor.state === "available" && descriptor.project_id === projectId &&
    descriptor.artifact_id === artifact.artifact_id && descriptor.sha256 === artifact.sha256 &&
    formats.includes(mime) && Number.isSafeInteger(size) && size > 0 && size <= maxBytes &&
    (artifact.mime === undefined || artifact.mime === mime) &&
    (artifact.size_bytes === undefined || artifact.size_bytes === size));
  const hasSize = artifact.width !== undefined || artifact.height !== undefined;
  if (hasSize) rasterDimensions(artifact.width!, artifact.height!);
  const url = await get<string>(path, size);
  const prefix = `data:${mime};base64,`;
  check(url.startsWith(prefix));
  const blob = await verifiedRaster(url.slice(prefix.length), {
    ...descriptor, width: artifact.width, height: artifact.height,
  }, maxBytes);
  await verifyLink();
  return blob;
}

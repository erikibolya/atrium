import { crc32, MAX_ZIP_BYTES, zip } from "./archive-zip.ts";
import {
  buildOfflineBundle, OfflineBundleError, parseOfflineBundle, type OfflineBundle,
} from "./offline.ts";
import { parsePngDataUrl, PNG_DATA_URL_PREFIX } from "./png.ts";
import {
  base64ToBytes, dataUrlToBlob, readStoredRecording, type RecordingDraft, type RecordingMediaStore,
} from "./recording-drafts.ts";
import { redactUrl } from "./redaction.ts";

const MiB = 1024 * 1024;

// Bound the input before serializing for the existing strict bundle parser.
// Derived files can duplicate all the base64 data; only validate their names
// and types here. Never trust their contents, even on a previously imported draft.
function validatedCopy(bundle: OfflineBundle): OfflineBundle {
  let remaining = 48 * MiB;
  function check(value: unknown, depth = 0) {
    remaining -= typeof value === "string" ? value.length : 16;
    if (depth > 16 || remaining < 0) throw new OfflineBundleError("Review metadata exceeds the export limit.");
    if (value && typeof value === "object") {
      for (const key of Object.keys(value)) {
        remaining -= key.length;
        check((value as Record<string, unknown>)[key], depth + 1);
      }
    }
  }
  const files = Object.fromEntries(Object.entries(bundle.files).map(([name, text]) => {
    if (typeof text !== "string") throw new OfflineBundleError("Invalid review file.");
    return [name, ""];
  }));
  const input = { ...bundle, files };
  check(input);
  try {
    return parseOfflineBundle(JSON.stringify(input));
  } catch {
    throw new OfflineBundleError("Invalid offline review bundle. Check draft IDs, media limits and annotations.");
  }
}

function screenshot(draft: OfflineBundle["drafts"][number]): Blob {
  const { media, image_data_url } = draft;
  const info = parsePngDataUrl(image_data_url);
  if (info.size_bytes > 25 * MiB || info.size_bytes !== media.size_bytes ||
      info.width !== media.width || info.height !== media.height) {
    throw new OfflineBundleError("PNG exceeds 25 MiB or does not match the draft.");
  }
  const bytes = base64ToBytes(image_data_url.slice(PNG_DATA_URL_PREFIX.length));
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.length);
  let hasPixels = false;
  for (let start = 8; start + 12 <= bytes.length; ) {
    const length = view.getUint32(start);
    const end = start + length + 12;
    if (end > bytes.length || (start === 8 && length !== 13) ||
        crc32(bytes.subarray(start + 4, end - 4)) !== view.getUint32(end - 4)) break;
    const type = view.getUint32(start + 4);
    if (type === 0x49444154 && length) hasPixels = true; // IDAT
    if (type === 0x49454e44) { // IEND
      if (length || !hasPixels || end !== bytes.length) break;
      return new Blob([bytes.buffer as ArrayBuffer], { type: info.mime });
    }
    start = end;
  }
  throw new OfflineBundleError("Corrupt or incomplete PNG evidence.");
}

async function recording(item: RecordingDraft, store: RecordingMediaStore, local?: RecordingDraft): Promise<Blob> {
  let blob: Blob | null;
  if (item.media_omitted) throw new OfflineBundleError("Recording data was omitted from the imported bundle.");
  try {
    if (item.media_data_url) {
      blob = dataUrlToBlob(item.media_data_url);
    } else {
      if (!local) throw new OfflineBundleError("Local recording reference is missing.");
      const current = await readStoredRecording(local, store);
      if (!current) throw new OfflineBundleError("Local recording revision changed.");
      blob = current.blob;
    }
  } catch (error) {
    if (error instanceof OfflineBundleError) throw error;
    throw new OfflineBundleError("Cannot read recording data from this device.");
  }
  if (!blob) throw new OfflineBundleError("Recording data is missing from this device.");
  const { mime, size_bytes } = item.media;
  if (blob.size !== size_bytes || blob.type.split(";")[0] !== mime) {
    throw new OfflineBundleError("Recording size or type does not match the draft.");
  }
  const header = new DataView(await blob.slice(0, 12).arrayBuffer());
  if (header.byteLength < 12 || (mime === "video/webm"
    ? header.getUint32(0) !== 0x1a45dfa3
    : header.getUint32(4) !== 0x66747970)) {
    throw new OfflineBundleError("Invalid recording container signature.");
  }
  return blob;
}

/** Export a complete review or fail. No queue, credentials or server lookups. */
export async function reviewArchive(
  bundle: OfflineBundle, mediaStore: RecordingMediaStore, localVideos: readonly RecordingDraft[],
): Promise<Blob> {
  const { drafts, recordings = [], traces = [], exported_at } = validatedCopy(bundle);
  const items = [...drafts, ...recordings, ...traces];
  if (!items.length) throw new OfflineBundleError("No evidence to export.");
  if (new Set(items.map(item => item.draft_id.toLowerCase())).size !== items.length) {
    throw new OfflineBundleError("Duplicate evidence IDs.");
  }
  if (recordings.reduce((sum, item) => sum + item.media.size_bytes, 0) > MAX_ZIP_BYTES) {
    throw new OfflineBundleError("Recordings exceed the 640 MiB ZIP limit.");
  }
  // Only modify the private snapshot returned by the parser.
  for (const item of items) {
    delete item.last_error;
    item.upload_state = "local";
    item.project_id = item.task_id = null;
    item.url = redactUrl(item.url);
    item.created_at = new Date(item.created_at).toISOString();
    item.updated_at = new Date(item.updated_at).toISOString();
    for (const annotation of item.annotations) {
      delete annotation.author;
      if (annotation.created_at) annotation.created_at = new Date(annotation.created_at).toISOString();
    }
  }
  const files = new Map<string, Blob>();
  // The portable manifest never carries authority to look up this device's blobs.
  const local = new Map(localVideos.map(draft => [draft.draft_id, { ...draft }]));
  for (const draft of drafts) files.set(`media/${draft.draft_id}.png`, screenshot(draft));
  for (const item of recordings) {
    const suffix = item.media.mime === "video/webm" ? "webm" : "mp4";
    files.set(`media/${item.draft_id}.${suffix}`, await recording(item, mediaStore, local.get(item.draft_id)));
    delete item.media_data_url;
    delete item.media_omitted;
  }
  const rebuilt = buildOfflineBundle(drafts, { now: exported_at, recordings: [...recordings, ...traces] });
  for (const [name, text] of Object.entries(rebuilt.files)) files.set(name, new Blob([text]));
  return zip(files);
}

/**
 * Manual screenshot import for Atrium Capture (file picker and clipboard paste).
 *
 * Imported images are validated by magic bytes (PNG/JPEG/WebP), bounded before decoding, and
 * normalized to PNG for the existing screenshot draft/upload pipeline. SVG and arbitrary text
 * files are rejected. No network or credential access happens here.
 */
import { newUuidV7 } from "@atrium/annotations";
import type { CaptureMessageKey } from "./catalog";
import {
  MAX_IMAGE_BYTES,
  bytesToBase64,
  isValidRegion,
  parseMediaDataUrl,
} from "./draft";
import type { CaptureSnapshot, NormalizedRegion } from "./types";

export type ScreenshotImportMime = "image/png" | "image/jpeg" | "image/webp";
export type ScreenshotImportErrorCode =
  | "unsupported_type"
  | "too_large"
  | "read_failed"
  | "decode_failed"
  | "invalid_dimensions";

export const SCREENSHOT_IMPORT_ACCEPT = "image/png,image/jpeg,image/webp";
export const MAX_IMPORT_IMAGE_DIMENSION = 16_384;
export const MAX_IMPORT_IMAGE_PIXELS = 64_000_000;

export class ScreenshotImportError extends Error {
  readonly code: ScreenshotImportErrorCode;

  constructor(code: ScreenshotImportErrorCode, message: string) {
    super(message);
    this.name = "ScreenshotImportError";
    this.code = code;
  }
}

const ERROR_KEYS: Record<ScreenshotImportErrorCode, CaptureMessageKey> = {
  unsupported_type: "capture.import.invalidType",
  too_large: "capture.import.tooLarge",
  read_failed: "capture.import.decodeFailed",
  decode_failed: "capture.import.decodeFailed",
  invalid_dimensions: "capture.import.dimensions",
};

export function screenshotImportErrorKey(error: unknown): CaptureMessageKey {
  if (error instanceof ScreenshotImportError) return ERROR_KEYS[error.code];
  if (error && typeof error === "object") {
    const code = (error as { code?: unknown }).code;
    if (typeof code === "string" && code in ERROR_KEYS) {
      return ERROR_KEYS[code as ScreenshotImportErrorCode];
    }
  }
  return "capture.import.decodeFailed";
}

function matchesAscii(bytes: Uint8Array, offset: number, text: string): boolean {
  if (bytes.length < offset + text.length) return false;
  for (let index = 0; index < text.length; index += 1) {
    if (bytes[offset + index] !== text.charCodeAt(index)) return false;
  }
  return true;
}

export function detectScreenshotMime(bytes: Uint8Array): ScreenshotImportMime | null {
  if (
    bytes.length >= 8 &&
    bytes[0] === 0x89 &&
    bytes[1] === 0x50 &&
    bytes[2] === 0x4e &&
    bytes[3] === 0x47 &&
    bytes[4] === 0x0d &&
    bytes[5] === 0x0a &&
    bytes[6] === 0x1a &&
    bytes[7] === 0x0a
  ) {
    return "image/png";
  }
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) {
    return "image/jpeg";
  }
  if (
    bytes.length >= 12 &&
    matchesAscii(bytes, 0, "RIFF") &&
    matchesAscii(bytes, 8, "WEBP")
  ) {
    return "image/webp";
  }
  return null;
}

function readUint32(bytes: Uint8Array, offset: number): number {
  return (
    ((bytes[offset]! << 24) >>> 0) +
    (bytes[offset + 1]! << 16) +
    (bytes[offset + 2]! << 8) +
    bytes[offset + 3]!
  );
}

function pngDimensions(bytes: Uint8Array): { width: number; height: number } | null {
  if (bytes.length < 24 || !matchesAscii(bytes, 12, "IHDR")) return null;
  const width = readUint32(bytes, 16);
  const height = readUint32(bytes, 20);
  if (width <= 0 || height <= 0) return null;
  return { width, height };
}

function validateDimensions(width: number, height: number): void {
  if (
    !Number.isInteger(width) ||
    !Number.isInteger(height) ||
    width <= 0 ||
    height <= 0 ||
    width > MAX_IMPORT_IMAGE_DIMENSION ||
    height > MAX_IMPORT_IMAGE_DIMENSION ||
    width * height > MAX_IMPORT_IMAGE_PIXELS
  ) {
    throw new ScreenshotImportError("invalid_dimensions", "Image dimensions are invalid.");
  }
}

async function readBlobBytes(blob: Blob): Promise<Uint8Array> {
  try {
    if (typeof blob.arrayBuffer === "function") {
      return new Uint8Array(await blob.arrayBuffer());
    }
    if (typeof FileReader !== "undefined") {
      return await new Promise<Uint8Array>((resolve, reject) => {
        const reader = new FileReader();
        reader.onerror = () =>
          reject(new ScreenshotImportError("read_failed", "Could not read image."));
        reader.onload = () => {
          if (reader.result instanceof ArrayBuffer) {
            resolve(new Uint8Array(reader.result));
          } else {
            reject(new ScreenshotImportError("read_failed", "Could not read image."));
          }
        };
        reader.readAsArrayBuffer(blob);
      });
    }
  } catch (error) {
    if (error instanceof ScreenshotImportError) throw error;
    throw new ScreenshotImportError("read_failed", "Could not read image.");
  }
  throw new ScreenshotImportError("read_failed", "Could not read image.");
}

function loadImageElement(dataUrl: string): Promise<HTMLImageElement> {
  if (typeof Image === "undefined" || typeof document === "undefined") {
    return Promise.reject(
      new ScreenshotImportError("decode_failed", "Image decoding is unavailable."),
    );
  }
  return new Promise<HTMLImageElement>((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () =>
      reject(new ScreenshotImportError("decode_failed", "The image could not be decoded."));
    image.src = dataUrl;
  });
}

async function rasterizeToPng(dataUrl: string): Promise<{
  dataUrl: string;
  width: number;
  height: number;
}> {
  const image = await loadImageElement(dataUrl);
  const width = Math.round(image.naturalWidth || image.width || 0);
  const height = Math.round(image.naturalHeight || image.height || 0);
  validateDimensions(width, height);
  let canvas: HTMLCanvasElement;
  try {
    canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
  } catch {
    throw new ScreenshotImportError("decode_failed", "The image could not be decoded.");
  }
  const context = typeof canvas.getContext === "function" ? canvas.getContext("2d") : null;
  if (!context) {
    throw new ScreenshotImportError("decode_failed", "The image could not be decoded.");
  }
  try {
    context.drawImage(image, 0, 0, width, height);
    const png = canvas.toDataURL("image/png");
    validatePngDataUrl(png);
    return { dataUrl: png, width, height };
  } catch (error) {
    if (error instanceof ScreenshotImportError) throw error;
    throw new ScreenshotImportError("decode_failed", "The image could not be decoded.");
  }
}

function validatePngDataUrl(dataUrl: string): void {
  const parsed = parseMediaDataUrl(dataUrl);
  if (!parsed || parsed.mime !== "image/png" || !dataUrl.startsWith("data:image/png;base64,")) {
    throw new ScreenshotImportError("decode_failed", "The image could not be decoded.");
  }
  if (parsed.decodedBytes > MAX_IMAGE_BYTES) {
    throw new ScreenshotImportError("too_large", "Image exceeds the 25 MiB limit.");
  }
}

/** A portal share ends as soon as the first frame arrives. The selection
 * must crop that exact frame, even if the desktop changes in the meantime. */
export function validateFrozenScreen(frame: CaptureSnapshot): void {
  validateDimensions(frame.width, frame.height);
  validatePngDataUrl(frame.image_data_url);
  if (frame.mode !== "screen" || frame.mime !== "image/png" || frame.source_id !== "portal:screen") {
    throw new ScreenshotImportError("decode_failed", "Invalid shared screen.");
  }
}

export async function cropFrozenScreen(frame: CaptureSnapshot, region: NormalizedRegion): Promise<CaptureSnapshot> {
  validateFrozenScreen(frame);
  if (!isValidRegion(region)) throw new ScreenshotImportError("invalid_dimensions", "Invalid crop.");
  const image = await loadImageElement(frame.image_data_url);
  if (image.naturalWidth !== frame.width || image.naturalHeight !== frame.height) {
    throw new ScreenshotImportError("invalid_dimensions", "Unexpected screen dimensions.");
  }
  const x = Math.round(frame.width * region.x);
  const y = Math.round(frame.height * region.y);
  const width = Math.min(frame.width, Math.round(frame.width * (region.x + region.width))) - x;
  const height = Math.min(frame.height, Math.round(frame.height * (region.y + region.height))) - y;
  validateDimensions(width, height);
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new ScreenshotImportError("decode_failed", "Could not crop the screenshot.");
  ctx.drawImage(image, x, y, width, height, 0, 0, width, height);
  const png = canvas.toDataURL("image/png");
  validatePngDataUrl(png);
  const scale = frame.scale_factor;
  return {
    ...frame, mode: "region", width, height,
    logical_width: Math.max(1, Math.round(width / scale)),
    logical_height: Math.max(1, Math.round(height / scale)),
    image_data_url: png, size_bytes: parseMediaDataUrl(png)!.decodedBytes,
  };
}

export interface ScreenshotImportOptions {
  now: Date;
  filename?: string;
}

/**
 * Reads a picked/pasted image and produces a validated PNG snapshot compatible with the
 * existing screenshot draft pipeline.
 */
export async function importScreenshotFile(
  file: Blob & { name?: string },
  options: ScreenshotImportOptions,
): Promise<CaptureSnapshot> {
  if (file.size > MAX_IMAGE_BYTES) {
    throw new ScreenshotImportError("too_large", "Image exceeds the 25 MiB limit.");
  }
  const bytes = await readBlobBytes(file);
  if (bytes.length === 0 || bytes.length > MAX_IMAGE_BYTES) {
    throw new ScreenshotImportError("too_large", "Image exceeds the 25 MiB limit.");
  }
  const mime = detectScreenshotMime(bytes);
  if (!mime) {
    throw new ScreenshotImportError(
      "unsupported_type",
      "Choose a PNG, JPEG or WebP image.",
    );
  }

  let width: number;
  let height: number;
  let pngDataUrl: string;
  if (mime === "image/png") {
    const dimensions = pngDimensions(bytes);
    if (!dimensions) {
      throw new ScreenshotImportError("decode_failed", "The PNG image is invalid.");
    }
    validateDimensions(dimensions.width, dimensions.height);
    width = dimensions.width;
    height = dimensions.height;
    pngDataUrl = `data:image/png;base64,${bytesToBase64(bytes)}`;
    validatePngDataUrl(pngDataUrl);
  } else {
    const sourceDataUrl = `data:${mime};base64,${bytesToBase64(bytes)}`;
    const converted = await rasterizeToPng(sourceDataUrl);
    width = converted.width;
    height = converted.height;
    pngDataUrl = converted.dataUrl;
  }
  const parsed = parseMediaDataUrl(pngDataUrl);
  if (!parsed || parsed.mime !== "image/png") {
    throw new ScreenshotImportError("decode_failed", "The image could not be decoded.");
  }

  const filename = (options.filename ?? file.name ?? "").trim() || "Imported screenshot";
  const capturedAt = options.now.toISOString();
  return {
    id: newUuidV7(options.now.getTime()),
    mode: "screen",
    source_id: "import",
    source_name: filename,
    mime: "image/png",
    width,
    height,
    logical_width: width,
    logical_height: height,
    scale_factor: 1,
    size_bytes: parsed.decodedBytes,
    image_data_url: pngDataUrl,
    captured_at: capturedAt,
  };
}

export interface ClipboardImageSource {
  items?: ArrayLike<{ kind?: string; getAsFile?: () => File | null }> | null;
  files?: ArrayLike<File> | null;
}

function isLikelyImageFile(file: File): boolean {
  if (typeof file.type === "string" && file.type.startsWith("image/")) return true;
  return /\.(png|jpe?g|webp)$/i.test(file.name ?? "");
}

/** Extracts the first image file from a paste event's clipboard data. */
export function clipboardImageFile(
  data: ClipboardImageSource | null | undefined,
): File | null {
  if (!data) return null;
  const files: File[] = [];
  const items = data.items;
  if (items) {
    for (let index = 0; index < items.length; index += 1) {
      const item = items[index];
      if (!item || item.kind !== "file" || typeof item.getAsFile !== "function") continue;
      const file = item.getAsFile();
      if (file) files.push(file);
    }
  }
  if (files.length === 0 && data.files) {
    for (let index = 0; index < data.files.length; index += 1) {
      const file = data.files[index];
      if (file) files.push(file);
    }
  }
  return files.find(isLikelyImageFile) ?? null;
}

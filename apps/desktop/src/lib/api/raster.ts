import { verifiedBlob } from "./verified-blob";

/** Bounded verification shared by the read-only Brief and proof previews. */
export interface RasterMetadata {
  mime: string;
  size_bytes: number;
  sha256: string;
  width?: number | null;
  height?: number | null;
}

function check(valid: unknown): asserts valid {
  if (!valid) throw new Error("Preview unavailable");
}

export function rasterDimensions(width: number, height: number) {
  check(Number.isInteger(width) && Number.isInteger(height) && width > 0 && height > 0 &&
    width <= 8192 && height <= 8192 && width * height <= 12_000_000);
  return { width, height };
}

// Inspect the encoded dimensions before handing any bytes to an image decoder.
// Only static rasters; exclude APNG and animated/extended WebP containers.
function rasterSize(data: string, mime: string) {
  const byte = (i: number) => data.charCodeAt(i);
  const be16 = (i: number) => byte(i) * 256 + byte(i + 1);
  const be32 = (i: number) => be16(i) * 65536 + be16(i + 2);
  if (mime === "image/png") {
    check(data.startsWith("\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"));
    const size = rasterDimensions(be32(16), be32(20));
    let hasImage = false;
    for (let offset = 33; offset + 12 <= data.length;) {
      const length = be32(offset);
      const type = data.slice(offset + 4, offset + 8);
      offset += 12 + length; // length, type, payload and CRC
      check(offset <= data.length && type !== "IHDR" && type !== "acTL");
      if (type === "IDAT" && length > 0) hasImage = true;
      if (type === "IEND") {
        check(hasImage && length === 0 && offset === data.length);
        return size;
      }
    }
    throw new Error("Incomplete PNG");
  }
  if (mime === "image/jpeg") {
    check(be16(0) === 0xffd8);
    for (let i = 2; i < data.length;) {
      check(byte(i++) === 0xff);
      while (byte(i) === 0xff) i++;
      const marker = byte(i++);
      const length = be16(i);
      check(length >= 2 && i + length <= data.length);
      if (marker === 0xc0 || marker === 0xc2) {
        check(length >= 8);
        return rasterDimensions(be16(i + 5), be16(i + 3));
      }
      check(marker === 0xdb || marker === 0xc4 || marker === 0xdd || marker === 0xfe ||
        (marker >= 0xe0 && marker <= 0xef));
      i += length;
    }
  }
  check(mime === "image/webp" && data.startsWith("RIFF") && data.slice(8, 12) === "WEBP");
  const le16 = (i: number) => byte(i) + byte(i + 1) * 256;
  if (data.slice(12, 16) === "VP8L") {
    check(data.length >= 25 && byte(20) === 0x2f);
    return rasterDimensions((le16(21) & 16383) + 1, (((le16(23) << 2) | (byte(22) >> 6)) & 16383) + 1);
  }
  check(data.length >= 30 && data.slice(12, 16) === "VP8 " && data.slice(23, 26) === "\x9d\x01\x2a");
  return rasterDimensions(le16(26) & 16383, le16(28) & 16383);
}

export async function verifiedRaster(encoded: string, meta: RasterMetadata, maxBytes: number) {
  return verifiedBlob(encoded, meta, maxBytes, data => {
    const { width, height } = meta;
    const actual = rasterSize(data, meta.mime);
    check((width == null && height == null) || (width === actual.width && height === actual.height));
  });
}

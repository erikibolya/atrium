// ZIP32, method STORE. Fixed DOS epoch and UTF-8 names; no platform-specific
// attributes. Keep immutable blobs as parts, reading only chunks to compute CRC.
const table = Uint32Array.from({ length: 256 }, (_, value) => {
  for (let bit = 0; bit < 8; bit++) value = (value >>> 1) ^ (value & 1 ? 0xedb88320 : 0);
  return value;
});

export function crc32(bytes: Uint8Array, previous = 0): number {
  let crc = ~previous;
  for (let i = 0; i < bytes.length; i++) crc = table[(crc ^ bytes[i]!) & 255]! ^ (crc >>> 8);
  return ~crc >>> 0;
}

async function checksum(blob: Blob): Promise<number> {
  const reader = blob.stream().getReader();
  let crc = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) return crc;
      crc = crc32(value, crc);
    }
  } finally {
    reader.releaseLock();
  }
}

export const MAX_ZIP_BYTES = 640 * 1024 * 1024;

export async function zip(files: ReadonlyMap<string, Blob>): Promise<Blob> {
  if (!files.size || files.size > 128) throw new Error("Invalid ZIP file count.");
  const encoder = new TextEncoder();
  const seen = new Set<string>();
  let size = 22;
  const entries = Array.from(files, ([path, blob]) => {
    const name = encoder.encode(path);
    if (name.length > 255 || seen.has(path.toLowerCase()) ||
        path.split("/").some(part => !/^[\p{L}\d_-][\p{L}\d._-]*$/u.test(part) ||
          part.endsWith(".") || /^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i.test(part))) {
      throw new Error("Unsafe or duplicate ZIP path.");
    }
    seen.add(path.toLowerCase());
    size += 76 + 2 * name.length + blob.size;
    if (size > MAX_ZIP_BYTES) throw new Error("ZIP exceeds the 640 MiB limit.");
    return { path, name, blob };
  });
  entries.sort((a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);

  const parts: BlobPart[] = [];
  const directory: BlobPart[] = [];
  let offset = 0;
  let directorySize = 0;
  for (const { name, blob } of entries) {
    const local = new DataView(new ArrayBuffer(30));
    local.setUint32(0, 0x04034b50, true);
    local.setUint16(4, 20, true);
    local.setUint16(6, 0x800, true);
    local.setUint16(12, 0x21, true);
    local.setUint32(14, await checksum(blob), true);
    local.setUint32(18, blob.size, true);
    local.setUint32(22, blob.size, true);
    local.setUint16(26, name.length, true);
    parts.push(local.buffer, name, blob);

    const central = new DataView(new ArrayBuffer(46));
    central.setUint32(0, 0x02014b50, true);
    central.setUint16(4, 20, true);
    new Uint8Array(central.buffer, 6).set(new Uint8Array(local.buffer, 4));
    central.setUint32(42, offset, true);
    directory.push(central.buffer, name);
    directorySize += 46 + name.length;
    offset += 30 + name.length + blob.size;
  }
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, entries.length, true);
  end.setUint16(10, entries.length, true);
  end.setUint32(12, directorySize, true);
  end.setUint32(16, offset, true);
  return new Blob([...parts, ...directory, end.buffer], { type: "application/zip" });
}

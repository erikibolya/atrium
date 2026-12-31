// Native Chromium WebM subset. The recorder produces one video track and
// unlaced SimpleBlocks or BlockGroups. Never search compressed frame data.
import type { FrameGap } from "../lib/recording-drafts.ts";

type VideoTiming = { last_ms: number; frame_gap?: FrameGap };
const SEGMENT = 0x18538067;
const CLUSTER = 0x1f43b675;
const INFO = 0x1549a966;
const TRACKS = 0x1654ae6b;
const VOID = 0xec;
const unsupported = Symbol("unsupported WebM");

function check(ok: unknown): asserts ok {
  if (!ok) throw unsupported;
}

interface Element {
  id: number;
  start: number;
  end: number;
  unknown: boolean;
}

// Keep a single forward window. A 12-byte EBML header plus the longest
// SimpleBlock prefix (8-byte track number, 2-byte offset, flags) fits in 23.
class Reader {
  blob: Blob;
  signal: AbortSignal;
  offset = 0;
  window = new Uint8Array();
  reads = 0;
  elements = 0;

  constructor(blob: Blob, signal: AbortSignal) {
    this.blob = blob;
    this.signal = signal;
  }

  byte(at: number): number {
    const b = this.window[at - this.offset];
    check(b !== undefined);
    return b;
  }

  uint(start: number, end: number): number {
    check(end > start && end - start <= 8);
    let value = 0;
    for (let i = start; i < end; i++) value = value * 256 + this.byte(i);
    check(Number.isSafeInteger(value));
    return value;
  }

  // Only a size VINT reserves all value bits set for unknown length. Check
  // this before numeric conversion: an eight-byte unknown size exceeds 2^53.
  vint(at: number, limit: number, kind: "id" | "size" | "track") {
    check(at < limit);
    const first = this.byte(at);
    const width = Math.clz32(first) - 23;
    const next = at + width;
    check(width <= (kind === "id" ? 4 : 8) && next <= limit);
    const marker = 256 >> width;
    let value = first - marker;
    let ones = value === marker - 1;
    for (let i = at + 1; i < next; i++) {
      const b = this.byte(i);
      ones &&= b === 255;
      value = value * 256 + b;
    }
    if (kind === "size" && ones) return { next, value: -1 };
    check(Number.isSafeInteger(value));
    if (kind === "id") {
      check(!ones);
      value = this.uint(at, next);
    }
    return { next, value };
  }

  async element(at: number, limit: number): Promise<Element> {
    this.signal.throwIfAborted();
    check(++this.elements <= 24000 && at < limit);
    if (Math.min(at + 23, limit) > this.offset + this.window.length) {
      check(++this.reads <= 8192);
      const end = Math.min(this.blob.size, at + 1024);
      this.window = new Uint8Array(await this.blob.slice(at, end).arrayBuffer());
      this.signal.throwIfAborted();
      check(this.window.length === end - at);
      this.offset = at;
    }
    const { value: id, next } = this.vint(at, limit, "id");
    const { value: length, next: start } = this.vint(next, limit, "size");
    const unknown = length === -1;
    check(!unknown || id === SEGMENT || id === CLUSTER);
    check(length <= limit - start);
    return { id, start, end: unknown ? limit : start + length, unknown };
  }

  async *fields(parent: Element) {
    for (let at = parent.start; at < parent.end;) {
      const child = await this.element(at, parent.end);
      check(!child.unknown);
      if (child.id !== VOID) yield child;
      at = child.end;
    }
  }
}

async function header(r: Reader, root: Element) {
  check(root.id === 0x1a45dfa3);
  let webm = false;
  for await (const { id, start, end } of r.fields(root)) {
    const value = r.uint(start, end);
    switch (id) {
      case 0x4282: // DocType
        check(!webm && end - start === 4 && value === 0x7765626d);
        webm = true;
        break;
      case 0x4286: case 0x42f7: check(value === 1); break;
      case 0x42f2: check(value === 4); break;
      case 0x42f3: check(value === 8); break;
      case 0x4287: case 0x4285: check(value >= 1 && value <= 4); break;
      default: throw unsupported;
    }
  }
  check(webm);
}

async function timeScale(r: Reader, info: Element) {
  let scale: number | undefined;
  for await (const { id, start, end } of r.fields(info)) {
    if (id === 0x2ad7b1) {
      check(scale === undefined);
      scale = r.uint(start, end);
      check(scale > 0);
    } else {
      // MuxingApp, WritingApp, DateUTC, Duration (never a frame timestamp).
      check([0x4d80, 0x5741, 0x4461, 0x4489].includes(id));
    }
  }
  return scale ?? 1_000_000;
}

async function videoTrack(r: Reader, tracks: Element) {
  let number: number | undefined;
  for await (const entry of r.fields(tracks)) {
    check(entry.id === 0xae && number === undefined);
    let video = false;
    let codec = false;
    let dimensions = false;
    for await (const field of r.fields(entry)) {
      const { id, start, end } = field;
      switch (id) {
        case 0xd7:
          check(number === undefined);
          number = r.uint(start, end);
          check(number > 0);
          break;
        case 0x83:
          check(!video && r.uint(start, end) === 1);
          video = true;
          break;
        case 0x86: // V_VP8, V_VP9, V_AV1
          check(!codec && end - start === 5 &&
            [0x565f565038, 0x565f565039, 0x565f415631].includes(r.uint(start, end)));
          codec = true;
          break;
        case 0xe0: {
          check(!dimensions);
          let width = false;
          let height = false;
          for await (const f of r.fields(field)) {
            if (f.id === 0xb0) {
              check(!width && r.uint(f.start, f.end) > 0);
              width = true;
            } else if (f.id === 0xba) {
              check(!height && r.uint(f.start, f.end) > 0);
              height = true;
            }
          }
          check(width && height);
          dimensions = true;
          break;
        }
        case 0x55ee: check(r.uint(start, end) <= 1); break; // MaxBlockAdditionID (alpha)
        // TrackUID, DefaultDuration, FlagLacing, CodecPrivate, Name, Language.
        case 0x73c5: case 0x23e383: case 0x9c: case 0x63a2: case 0x536e: case 0x22b59c: break;
        default: throw unsupported;
      }
    }
    check(number !== undefined && video && codec && dimensions);
  }
  check(number !== undefined);
  return number;
}

// Chromium can carry an alpha plane in BlockAdditions. It shares the main
// Block's PTS. Neither the alpha bytes nor references are additional frames.
async function groupTime(r: Reader, group: Element, track: number, base: number) {
  let pts: number | undefined;
  for await (const field of r.fields(group)) {
    if (field.id === 0xa1) {
      check(pts === undefined);
      pts = blockTime(r, field, track, base);
    } else if (field.id === 0x75a1) {
      for await (const more of r.fields(field)) {
        check(more.id === 0xa6);
        for await (const addition of r.fields(more)) {
          if (addition.id === 0xee) check(r.uint(addition.start, addition.end) === 1);
          else check(addition.id === 0xa5);
        }
      }
    } else {
      check(field.id === 0xfb || field.id === 0x9b); // ReferenceBlock, BlockDuration
      check(field.end > field.start && field.end - field.start <= 8);
    }
  }
  check(pts !== undefined);
  return pts;
}

function blockTime(r: Reader, block: Element, track: number, base: number) {
  const { start, end } = block;
  const { value, next } = r.vint(start, end, "track");
  check(value === track && next + 3 < end);
  const flags = r.byte(next + 2);
  check(block.id === 0xa3 ? (flags & 0x7e) === 0 : flags === 0);
  const relative = (r.uint(next, next + 2) << 16) >> 16;
  const pts = base + relative;
  check(Number.isSafeInteger(pts) && pts >= 0);
  return pts;
}

async function inspect(r: Reader) {
  const size = r.blob.size;
  check(size > 0 && size <= 500 * 1024 ** 2);
  const root = await r.element(0, size);
  await header(r, root);
  const segment = await r.element(root.end, size);
  check(segment.id === SEGMENT && segment.end === size);
  let scale: number | undefined;
  let track: number | undefined;
  // The element cap also bounds this array. Presentation order need not be
  // file order, so a running maximum alone would report spurious intervals.
  const timestamps: number[] = [];
  let at = segment.start;
  while (at < size) {
    const item = await r.element(at, size);
    at = item.end;
    if (item.id === VOID) continue;
    if (item.id === INFO) {
      check(scale === undefined);
      scale = await timeScale(r, item);
    } else if (item.id === TRACKS) {
      check(track === undefined);
      track = await videoTrack(r, item);
    } else {
      check(item.id === CLUSTER && track !== undefined && scale !== undefined);
      let base: number | undefined;
      let frames = 0;
      at = item.start;
      while (at < item.end) {
        const child = await r.element(at, item.end);
        // A sibling Cluster closes an unknown-sized Cluster only at an
        // element boundary. A finite Cluster may never contain another one.
        if (item.unknown && child.id === CLUSTER) break;
        const { id, start, end } = child;
        at = end;
        if (id === VOID) continue;
        if (id === 0xe7) {
          check(base === undefined);
          base = r.uint(start, end);
          continue;
        }
        check((id === 0xa3 || id === 0xa0) && base !== undefined);
        const pts = id === 0xa3 ? blockTime(r, child, track, base) :
          await groupTime(r, child, track, base);
        timestamps.push(pts);
        frames++;
      }
      check(frames > 0);
    }
  }
  check(timestamps.length && scale !== undefined);
  timestamps.sort((a, b) => a - b);
  let start = 0;
  let end = 0;
  for (let i = 1; i < timestamps.length; i++) {
    const a = timestamps[i - 1]!;
    const b = timestamps[i]!;
    if (b - a > end - start) {
      start = a;
      end = b;
    }
  }
  // Round fractional milliseconds upward so a cap crossing stays visible.
  const ns = BigInt(scale);
  const ms = (pts: number) => Number((BigInt(pts) * ns + 999999n) / 1000000n);
  const last_ms = ms(timestamps.at(-1)!);
  check(Number.isSafeInteger(last_ms));
  const timing: VideoTiming = { last_ms };
  if (BigInt(end - start) * ns >= 1_000_000_000n) {
    timing.frame_gap = { start_ms: ms(start), end_ms: ms(end) };
  }
  return timing;
}

/** Latest video PTS from the container origin and longest interval ≥1 s.
 * A static source can also have long intervals between frames.
 * Null denotes an unsupported/ambiguous layout. Preserve cancellation and I/O errors. */
export async function webmTiming(blob: Blob, signal: AbortSignal): Promise<VideoTiming | null> {
  signal.throwIfAborted();
  try {
    const end = await inspect(new Reader(blob, signal));
    signal.throwIfAborted();
    return end;
  } catch (error) {
    signal.throwIfAborted();
    if (error === unsupported) return null;
    throw error;
  }
}

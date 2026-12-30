import test from "node:test";
import assert from "node:assert/strict";
import { webmTiming } from "../src/offscreen/webm-end.ts";

async function webmEndMs(input: Blob, signal: AbortSignal) {
  return (await webmTiming(input, signal))?.last_ms ?? null;
}

type Bytes = number[];
function uint(n: number): Bytes {
  const bytes = [n % 256];
  while ((n = Math.floor(n / 256))) bytes.unshift(n % 256);
  return bytes;
}
function size(n: number): Bytes {
  let marker = 128;
  while (n >= marker - 1) marker *= 128;
  return uint(marker + n);
}
function el(id: number, ...parts: Bytes[]): Bytes {
  const body = parts.flat();
  return uint(id).concat(size(body.length), body);
}
const text = (s: string) => Array.from(new TextEncoder().encode(s));
const ebml = el(0x1a45dfa3, el(0x4282, text("webm")));
const segment = [...uint(0x18538067), 1, 255, 255, 255, 255, 255, 255, 255];
const info = (scale = 1_000_000) => el(0x1549a966, el(0x2ad7b1, uint(scale)));
const entry = (type = 1, track = 1) => el(0xae, el(0xd7, uint(track)), el(0x83, [type]),
  el(0x86, text("V_VP8")), el(0xe0, el(0xb0, [64]), el(0xba, [48])));
const tracks = el(0x1654ae6b, entry());
const prefix = ebml.concat(segment, info(), tracks);
const cluster = (time: number) => [...uint(0x1f43b675), 255, ...el(0xe7, uint(time))];
const block = (pts: number, flags = 128, track = 1, body = [1]) =>
  el(0xa3, size(track), [(pts >> 8) & 255, pts & 255, flags], body);
const blob = (...parts: Bytes[]) => new Blob(parts.map(p => Uint8Array.from(p)));
const end = (...parts: Bytes[]) => webmEndMs(blob(...parts), new AbortController().signal);

test("streaming WebM: report last presentation time, including a gap and a signed offset", async () => {
  assert.equal(await end(prefix, cluster(0), block(0), block(50), cluster(119900), block(-91)), 119809);
  assert.equal(await end(prefix, cluster(0), block(0)), 0);
  assert.equal(await end(prefix, cluster(120000), block(1)), 120001);
  assert.equal(await end(prefix, cluster(32768), block(-32768), block(32767)), 65535);
  assert.equal(await end(prefix, cluster(100), block(12), block(-1)), 112);
});

test("the largest interval uses adjacent presentation times, independent of packet order", async () => {
  const timing = (...pts: number[]) =>
    webmTiming(blob(prefix, cluster(0), ...pts.map(p => block(p))), new AbortController().signal);
  assert.deepEqual(await timing(0, 999, 1850, 999), { last_ms: 1850 });
  assert.deepEqual(await timing(0, 2000, 1000, 3000), {
    last_ms: 3000, frame_gap: { start_ms: 0, end_ms: 1000 },
  });
  assert.deepEqual(await timing(0, 70, 50, 1050, 3050, 1210, 3220), {
    last_ms: 3220, frame_gap: { start_ms: 1210, end_ms: 3050 },
  });
  // A delay before the first frame and a single timestamp are not gaps between frames.
  assert.deepEqual(await timing(8000), { last_ms: 8000 });
  assert.deepEqual(await webmTiming(blob(ebml, segment, info(500000), tracks,
    cluster(1), block(0), block(1999)), new AbortController().signal), { last_ms: 1000 });
});

test("finite parents, time scale, wide track number and skipped fake headers", async () => {
  const fake = cluster(999999).concat(block(0));
  const data = el(0x1f43b675, el(0xe7, [1]), block(4, 128, 300, fake));
  assert.equal(await end(ebml, el(0x18538067, info(2_000_000), el(0x1654ae6b, entry(1, 300)),
    el(0xec, fake), data)), 10);
  assert.equal(await end(ebml, segment, el(0x1549a966), tracks, cluster(100), block(2)), 102);
  assert.equal(await end(ebml, segment, info(500000), tracks, cluster(240001), block(0)), 120001);
  assert.equal(await end(prefix, cluster(0), block(0, 128, 1, Array(1024).fill(0xa3)), block(97)), 97);
});

test("Chromium alpha BlockGroup carries exactly one main block across cache windows", async () => {
  const alpha = el(0x75a1, el(0xa6, el(0xee, [1]), el(0xa5, cluster(999999), block(1))));
  const video = el(0xa1, [129, 255, 254, 0], Array(2048).fill(1));
  const alphaTracks = el(0x1654ae6b, el(0xae, entry().slice(2), el(0x55ee, [1])));
  assert.equal(await end(ebml, segment, info(), alphaTracks, cluster(120),
    el(0xa0, video, alpha, el(0xfb, [255]))), 118);
  assert.equal(await end(prefix, cluster(120), el(0xa0, video, video)), null);
  assert.equal(await end(prefix, cluster(120), el(0xa0, alpha)), null);
});

test("reject ambiguous timing, unsupported block layouts and invalid tracks", async () => {
  for (const bad of [
    info(0).concat(tracks), info().concat(info(), tracks),
    el(0x1549a966, el(0x2ad7b1, [1]), el(0x2ad7b1, [1])).concat(tracks),
    info().concat(el(0x1654ae6b, entry(2))), info().concat(el(0x1654ae6b, entry(), entry())),
    info().concat(el(0x1654ae6b, el(0xae, el(0xd7, [1]), el(0x83, [1])))),
    info().concat(el(0x1654ae6b, entry(1, 0))), info(), tracks,
    info().concat(el(0x1654ae6b, el(0xae, entry().slice(2), el(0x23314f, [1])))),
    info(Number.MAX_SAFE_INTEGER).concat(tracks, cluster(10000000), block(0)),
  ]) assert.equal(await end(ebml, segment, bad, cluster(0), block(1)), null);
  for (const bad of [
    block(-1), block(1, 128, 2), block(1, 130), block(1, 128, 1, []),
    el(0xe7, [2]).concat(block(1)), el(0xa0, el(0xa1, [129, 0, 0, 2, 1])),
    block(2).concat([0xa3, 255]), block(1).concat(segment), block(1).concat(cluster(3)),
    block(1).concat([0xec, 0]), block(1).concat([0xec, 1, 254, 255, 255, 255, 255, 255, 255]),
    block(1).concat([0xec, 255]), block(1).concat(el(0xa3, [0, 0, 0, 0, 1])),
  ]) assert.equal(await end(prefix, cluster(0), bad), null);
});

test("reject malformed headers, truncated elements and work beyond the element budget", async () => {
  const valid = prefix.concat(cluster(0), block(0));
  for (let i = 0; i < valid.length; i++) assert.equal(await end(valid.slice(0, i)), null);
  assert.equal(await end(el(0x1a45dfa3, el(0x4282, text("matroska"))), valid.slice(ebml.length)), null);
  assert.equal(await end(prefix, el(0x1f43b675, el(0xe7, [0]), block(1).slice(0, -1)), [1]), null);
  assert.equal(await end(prefix, cluster(0), block(1), Array(30000).fill([0xec, 128]).flat()), null);
});

test("500 MiB sparse payload is skipped, with bounded slices and no whole-blob read", async () => {
  const cap = 500 * 1024 ** 2;
  const suffix = block(119);
  const start = prefix.concat(cluster(119000), [0xec]);
  // Five-byte EBML size; the virtual Void spans almost the entire file.
  const head = start.concat(size(cap - start.length - 5 - suffix.length));
  let read = 0;
  class Sparse extends Blob {
    override get size() { return cap; }
    override slice(from = 0, to = this.size) {
      read += to - from;
      assert.ok(to - from <= 4096 && from >= 0 && to <= this.size);
      const bytes = new Uint8Array(to - from);
      for (let i = from; i < to; i++) bytes[i - from] = head[i] ?? suffix[i - cap + suffix.length] ?? 0;
      return new Blob([bytes]);
    }
  }
  assert.equal(await webmEndMs(new Sparse(), new AbortController().signal), 119119);
  assert.ok(read > 0 && read <= 8192);
  class TooBig extends Sparse { override get size() { return cap + 1; } }
  assert.equal(await webmEndMs(new TooBig(), new AbortController().signal), null);
});

test("full 3600-frame budget and a separate hard bound on sparse reads", async () => {
  const clusters = Array.from({ length: 120 }, (_, second) =>
    cluster(second * 1000).concat(...Array.from({ length: 30 }, (_, i) => block(i * 33))));
  assert.equal(await end(prefix, ...clusters), 119957);

  // Repeat a single Void header at each requested offset without allocating
  // an 8 MiB fixture. An unlimited reader would eventually reach the block.
  let calls = 0;
  const head = prefix.concat(cluster(0));
  const padding = el(0xec, Array(1021).fill(0));
  class ManyReads extends Blob {
    override get size() { return head.length + 8200 * padding.length + block(1).length; }
    override slice(from = 0, to = this.size) {
      calls++;
      const bytes = new Uint8Array(to - from);
      for (let i = from; i < to; i++) {
        const index = i - head.length;
        bytes[i - from] = index < 0 ? head[i]! : index < 8200 * padding.length
          ? padding[index % padding.length]! : block(1)[index - 8200 * padding.length]!;
      }
      return new Blob([bytes]);
    }
  }
  assert.equal(await webmEndMs(new ManyReads(), new AbortController().signal), null);
  assert.equal(calls, 8192);
});

test("retain abort reason before inspection and during a slice", async () => {
  const controller = new AbortController();
  const reason = new Error("cancelled");
  class Interrupted extends Blob {
    override slice(from?: number, to?: number) {
      controller.abort(reason);
      return super.slice(from, to);
    }
  }
  const input = new Interrupted([blob(prefix, cluster(0), block(0))]);
  await assert.rejects(webmEndMs(input, controller.signal), error => error === reason);
  await assert.rejects(webmEndMs(input, controller.signal), error => error === reason);
});

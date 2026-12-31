import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { openSync, closeSync, readFileSync, truncateSync, writeSync } from "node:fs";

export const limit = 500 * 1024 ** 2;
export const timing = { width: 320, height: 180, duration_ms: 1000, fps: 10, frame_count: 10 };

// FFmpeg writes a fixed eight-byte Segment size on seekable output. Extend
// that Segment with a global EBML Void, preserving all seek and cue offsets.
// The hole reads as zeros; both HTTP bodies still carry every byte.
export function generate(path) {
  execFileSync("ffmpeg", ["-nostdin", "-v", "error", "-f", "lavfi", "-i",
    "testsrc2=size=320x180:rate=10:duration=1", "-an", "-c:v", "libvpx", "-threads", "1", path]);
  const clip = readFileSync(path);
  const segment = clip.indexOf(Buffer.from("18538067", "hex"));
  assert.ok(segment > 0);
  const start = segment + 12;
  const marker = 1n << 56n;
  assert.equal(clip.readBigUInt64BE(segment + 4), marker + BigInt(clip.length - start));
  function resize(size) {
    const header = Buffer.alloc(9);
    header[0] = 0xec;
    const fd = openSync(path, "r+");
    try {
      header.writeBigUInt64BE(marker + BigInt(size - start), 1);
      assert.equal(writeSync(fd, header, 1, 8, segment + 4), 8);
      header.writeBigUInt64BE(marker + BigInt(size - clip.length - header.length), 1);
      assert.equal(writeSync(fd, header, 0, header.length, clip.length), header.length);
    } finally {
      closeSync(fd);
    }
    truncateSync(path, size);
  }
  resize(limit);
  return () => resize(limit + 1);
}

export function verify(path, size = limit) {
  const { streams, format } = JSON.parse(execFileSync("ffprobe", ["-v", "error",
    "-count_frames", "-show_streams", "-show_format", "-of", "json", path]));
  assert.equal(streams.length, 1);
  const [stream] = streams;
  assert.equal(stream.codec_name, "vp8");
  assert.equal(stream.width, timing.width);
  assert.equal(stream.height, timing.height);
  assert.equal(stream.avg_frame_rate, `${timing.fps}/1`);
  assert.equal(Number(stream.nb_read_frames), timing.frame_count);
  assert.equal(Number(format.duration) * 1000, timing.duration_ms);
  assert.equal(Number(format.size), size);
  // Decode the entire clip, including the first and last presentation timestamps.
  const frames = execFileSync("ffmpeg", ["-nostdin", "-v", "error", "-xerror", "-i", path,
    "-fps_mode", "passthrough", "-f", "framehash", "-"], { encoding: "utf8" });
  assert.match(frames, /^#tb 0: 1\/10$/m);
  const rows = frames.trim().split("\n").filter(line => !line.startsWith("#"));
  assert.deepEqual(rows.map(row => Number(row.split(",")[2])), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
  assert.notEqual(rows[0].split(",").at(-1), rows.at(-1).split(",").at(-1));
}
